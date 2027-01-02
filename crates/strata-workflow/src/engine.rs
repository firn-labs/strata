//! Flow execution (WORKFLOW-04, WORKFLOW-05, WORKFLOW-08).
//!
//! A run lives in the database: which nodes are still to visit, and a record
//! of every step taken. [`work`] takes one run that is due, performs exactly
//! one step, and saves the outcome, so an engine can stop at any moment and
//! this or another one goes on from there.
//!
//! Whoever works on a run holds a lease. If the engine dies, the lease runs
//! out and the step is done again. Steps are written so that this does no
//! harm: they look at the document first and do nothing if it already is
//! the way they want it. An engine that merely was too slow finds its lease
//! gone when it wants to save, and its result is dropped.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{Call, CallAnswer, DocumentId, NewNotification, NotificationKind};
use tokio::sync::watch;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::AppState;
use crate::config::{Action, NodeConfig};
use crate::error::ApiError;
use crate::flow::{FlowDefinition, FlowId, FlowNode, NodeKind};
use crate::server::{Document, Failure, Mandate};
use crate::template::Values;
use crate::{tasks, triggers};

/// Ceiling on steps per run. Circles through an approval are allowed, so
/// this only stops what nobody meant.
pub const MAX_STEPS: i32 = 1000;

/// A step takes at most two requests to the server, with ten seconds for the
/// first and thirty for the second.
const LEASE: SignedDuration = SignedDuration::from_secs(60);

/// Attempts at one step, over about six hours.
const MAX_ATTEMPTS: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(pub Uuid);

impl std::fmt::Display for RunId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", try_from = "String")]
pub enum RunStatus {
    /// Has steps to do, now or after a pause between attempts.
    Running,
    /// Somebody has to decide.
    Waiting,
    Completed,
    Failed,
    Canceled,
}

impl RunStatus {
    pub fn name(self) -> &'static str {
        match self {
            RunStatus::Running => "running",
            RunStatus::Waiting => "waiting",
            RunStatus::Completed => "completed",
            RunStatus::Failed => "failed",
            RunStatus::Canceled => "canceled",
        }
    }
}

impl TryFrom<String> for RunStatus {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        [
            RunStatus::Running,
            RunStatus::Waiting,
            RunStatus::Completed,
            RunStatus::Failed,
            RunStatus::Canceled,
        ]
        .into_iter()
        .find(|status| status.name() == name)
        .ok_or_else(|| format!("unknown status {name:?}"))
    }
}

/// What came of a step, as the log keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum StepOutcome {
    /// A trigger node accepted the run's input.
    Triggered,
    /// A step node did its work.
    Executed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// A condition node evaluated its expression and chose a branch.
    Decided {
        branch: String,
        reason: String,
        /// The value it looked at, if there was one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actual: Option<Value>,
    },
    /// Somebody decided.
    Answered {
        branch: String,
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
    },
    /// The node could not be executed; the run stops here as failed.
    Failed { error: String },
}

/// What a new run starts with.
pub(crate) struct NewRun<'a> {
    pub flow: FlowId,
    pub version: i32,
    pub responsible: &'a str,
    /// `None` for a schedule.
    pub triggered_by: Option<&'a str>,
    pub trigger_node: &'a str,
    pub document: Option<DocumentId>,
    pub input: &'a Value,
    /// The flows whose runs led to this one.
    pub chain: &'a [Uuid],
}

/// Put a run where [`work`] finds it. `None` if the flow was switched off or
/// deleted in the meantime.
pub(crate) async fn start(
    conn: &mut PgConnection,
    new: NewRun<'_>,
) -> Result<Option<RunId>, ApiError> {
    // Waits for whoever is changing the flow. Deleting it cancels its runs,
    // so none may appear afterwards.
    let on = sqlx::query("SELECT 1 FROM flows WHERE id = $1 AND enabled FOR KEY SHARE")
        .bind(new.flow.0)
        .fetch_optional(&mut *conn)
        .await?;
    if on.is_none() {
        return Ok(None);
    }
    let id = RunId(Uuid::new_v4());
    let mut chain = new.chain.to_vec();
    chain.push(new.flow.0);
    sqlx::query(
        "INSERT INTO runs (id, flow, version, status, responsible, triggered_by, trigger_node,
             document, input, started_at, next_at, pending, chain)
         VALUES ($1, $2, $3, 'running', $4, $5, $6, $7, $8, $9, $9, ARRAY[$6], $10)",
    )
    .bind(id.0)
    .bind(new.flow.0)
    .bind(new.version)
    .bind(new.responsible)
    .bind(new.triggered_by)
    .bind(new.trigger_node)
    .bind(new.document.map(|document| document.0))
    .bind(new.input)
    .bind(strata_db::now().to_sqlx())
    .bind(chain)
    .execute(conn)
    .await?;
    Ok(Some(id))
}

/// A run somebody holds the lease for.
#[derive(sqlx::FromRow)]
struct Claimed {
    id: Uuid,
    lease: Uuid,
    flow: Uuid,
    responsible: Option<String>,
    document: Option<Uuid>,
    input: Value,
    pending: Vec<String>,
    steps: i32,
    attempts: i32,
    #[sqlx(json)]
    definition: FlowDefinition,
}

impl Claimed {
    fn mandate(&self) -> Result<Mandate<'_>, Failure> {
        let person = self
            .responsible
            .as_deref()
            .ok_or_else(|| Failure::Refused("nobody is responsible for the flow".into()))?;
        Ok(Mandate {
            person,
            run: Some(self.id),
        })
    }

    fn document(&self) -> Result<DocumentId, Failure> {
        self.document
            .map(DocumentId)
            .ok_or_else(|| Failure::Refused("this run is not about a document".into()))
    }
}

/// Take the run that has been due the longest. Two engines never get the
/// same one.
async fn claim(state: &AppState) -> Result<Option<Claimed>, ApiError> {
    let now = strata_db::now();
    Ok(sqlx::query_as(
        "UPDATE runs r SET lease = $1, leased_until = $3
         FROM flow_versions v
         WHERE r.id = (
             SELECT id FROM runs
             WHERE status = 'running' AND next_at <= $2
               AND (leased_until IS NULL OR leased_until < $2)
             ORDER BY next_at LIMIT 1 FOR UPDATE SKIP LOCKED
         ) AND v.flow = r.flow AND v.version = r.version
         RETURNING r.id, r.lease, r.flow, r.responsible, r.document, r.input, r.pending, r.steps,
                   r.attempts, v.definition",
    )
    .bind(Uuid::new_v4())
    .bind(now.to_sqlx())
    .bind((now + LEASE).to_sqlx())
    .fetch_optional(&state.pool)
    .await?)
}

/// What to do after trying a node.
enum Next {
    /// With values to add to the run's input.
    Go(StepOutcome, Option<Value>),
    Ask,
    Retry(String),
}

/// Perform one step of one run. Returns whether there was one to do.
pub async fn work(state: &AppState) -> Result<bool, ApiError> {
    let Some(run) = claim(state).await? else {
        return Ok(false);
    };
    let started_at = strata_db::now();
    // Cannot happen, as the structure is checked before anything is stored.
    // But such a run must not be picked up forever.
    let Some(node) = run.pending.last().and_then(|id| run.definition.node(id)) else {
        sqlx::query(
            "UPDATE runs SET status = 'failed', error = 'the next step is missing',
                 finished_at = $2
             WHERE id = $1",
        )
        .bind(run.id)
        .bind(started_at.to_sqlx())
        .execute(&state.pool)
        .await?;
        return Ok(true);
    };
    let failed = |error: String| Next::Go(StepOutcome::Failed { error }, None);
    let next = if run.steps >= MAX_STEPS {
        failed(format!(
            "the run has taken {MAX_STEPS} steps without an end"
        ))
    } else {
        match perform(state, &run, node).await {
            Ok(next) => next,
            Err(Failure::NotFound(reason) | Failure::Refused(reason)) => failed(reason),
            Err(Failure::Temporary(reason)) if run.attempts + 1 >= MAX_ATTEMPTS => {
                failed(format!("given up after {MAX_ATTEMPTS} attempts: {reason}"))
            }
            Err(Failure::Temporary(reason)) => Next::Retry(reason),
        }
    };
    match next {
        Next::Go(outcome, values) => {
            let mut tx = state.pool.begin().await?;
            if finish_step(&mut tx, &run, node, outcome, values, started_at).await? {
                tx.commit().await?;
            }
        }
        Next::Ask => {
            let mut tx = state.pool.begin().await?;
            // Not if the run was canceled meanwhile.
            let waiting = sqlx::query(
                "UPDATE runs SET status = 'waiting', lease = NULL, leased_until = NULL,
                     attempts = 0, last_error = NULL
                 WHERE id = $1 AND lease = $2 AND status = 'running'",
            )
            .bind(run.id)
            .bind(run.lease)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if waiting == 1 {
                tasks::open(&mut tx, run.id, run.flow, run.document, node).await?;
                tx.commit().await?;
            }
        }
        Next::Retry(reason) => {
            sqlx::query(
                "UPDATE runs SET attempts = attempts + 1, last_error = $3, next_at = $4,
                     lease = NULL, leased_until = NULL
                 WHERE id = $1 AND lease = $2",
            )
            .bind(run.id)
            .bind(run.lease)
            .bind(&reason)
            .bind((strata_db::now() + pause(run.attempts)).to_sqlx())
            .execute(&state.pool)
            .await?;
        }
    }
    Ok(true)
}

/// Ten seconds after the first failure, then three times as long each time,
/// up to an hour.
pub(crate) fn pause(failures_before: i32) -> SignedDuration {
    let seconds = 10 * 3_i64.pow(failures_before.clamp(0, 6).unsigned_abs());
    SignedDuration::from_secs(seconds.min(3600))
}

async fn perform(state: &AppState, run: &Claimed, node: &FlowNode) -> Result<Next, Failure> {
    let config = NodeConfig::of(node).map_err(Failure::Refused)?;
    Ok(match config {
        NodeConfig::Trigger(_) => Next::Go(StepOutcome::Triggered, None),
        NodeConfig::Approval(_) => Next::Ask,
        NodeConfig::Condition(condition) => {
            let document = match condition.needs_document() {
                true => Some(
                    state
                        .server
                        .document(run.mandate()?, run.document()?)
                        .await?,
                ),
                false => None,
            };
            let (holds, reason, actual) = condition
                .decide(document.as_ref(), &run.input)
                .map_err(Failure::Refused)?;
            let branch = holds.to_string();
            let outcome = StepOutcome::Decided {
                branch,
                reason,
                actual,
            };
            Next::Go(outcome, None)
        }
        NodeConfig::Step(action) => {
            let document = match action.needs_document() {
                true => {
                    let id = run.document()?;
                    Some(state.server.document(run.mandate()?, id).await?)
                }
                false => None,
            };
            let (detail, values) = act(state, run, document.as_ref(), &action).await?;
            let detail = Some(detail);
            Next::Go(StepOutcome::Executed { detail }, values)
        }
    })
}

/// Do what the step says, unless the document already is that way, and tell
/// what was done. Values to keep come second.
async fn act(
    state: &AppState,
    run: &Claimed,
    document: Option<&Document>,
    action: &Action,
) -> Result<(String, Option<Value>), Failure> {
    let (server, mandate) = (&state.server, run.mandate()?);
    let gaps = Values {
        id: run.document.map(DocumentId),
        document,
        input: &run.input,
    };
    // The same for every attempt at this step.
    let key = format!("{}-{}", run.id, run.steps);
    let looked_at = || {
        document
            .zip(run.document.map(DocumentId))
            .ok_or_else(|| Failure::Refused("this run is not about a document".into()))
    };
    let done = match action {
        Action::SetMetadata { values } => {
            let (document, id) = looked_at()?;
            let keys: Vec<_> = values.keys().map(String::as_str).collect();
            let keys = keys.join(", ");
            let values: BTreeMap<&String, Option<String>> = values
                .iter()
                .map(|(key, value)| {
                    let value = value.as_ref().map(|value| gaps.text(value));
                    Ok((key, value.transpose()?))
                })
                .collect::<Result<_, String>>()
                .map_err(Failure::Refused)?;
            if values
                .iter()
                .all(|(key, value)| document.metadata.get(*key) == value.as_ref())
            {
                format!("already set: {keys}")
            } else {
                let changes = json!({ "set_metadata": values });
                server.update(mandate, id, changes).await?;
                format!("set: {keys}")
            }
        }
        Action::Move { folder } => {
            let (document, id) = looked_at()?;
            if document.folder.as_ref() == Some(folder) {
                format!("already in {folder}")
            } else {
                let changes = json!({ "folder": folder });
                server.update(mandate, id, changes).await?;
                format!("moved to {folder}")
            }
        }
        Action::ChangeStatus { to, comment } => {
            let (document, id) = looked_at()?;
            if document.status == *to {
                format!("already {to}")
            } else {
                server
                    .change_status(mandate, id, *to, comment.as_deref())
                    .await?;
                format!("from {} to {to}", document.status)
            }
        }
        Action::Notify { to, text } => {
            let news = NewNotification {
                to: to.clone(),
                kind: NotificationKind::Message,
                subject: run.definition.name.clone(),
                text: text.clone(),
                document: gaps.id,
                task: None,
                key,
            };
            let notified = server.notify(Some(mandate), &news).await?;
            format!("notified: {notified}")
        }
        Action::Call {
            connection,
            method,
            path,
            body,
            save,
        } => {
            let body = body.as_ref().map(|body| gaps.json(body)).transpose();
            let call = Call {
                connection: connection.clone(),
                method: *method,
                path: gaps.url(path).map_err(Failure::Refused)?,
                body: body.map_err(Failure::Refused)?,
                document: gaps.id,
                key,
            };
            let answer = server.call(mandate, &call).await?;
            return judge(&call, &answer, save);
        }
    };
    Ok((done, None))
}

/// Longer values are not kept.
const MAX_KEPT: usize = 4000;

/// Whether a call did what it should, and what to keep of the answer. What
/// else the other system says stays out of the log, whatever it is.
fn judge(
    call: &Call,
    answer: &CallAnswer,
    save: &BTreeMap<String, String>,
) -> Result<(String, Option<Value>), Failure> {
    let status = answer.status;
    let (connection, method) = (&call.connection, call.method.name());
    let said = format!("{method} {} on {connection} answered {status}", call.path);
    match status {
        200..=299 => {}
        408 | 425 | 429 | 500..=599 => return Err(Failure::Temporary(said)),
        300..=399 => {
            return Err(Failure::Refused(format!(
                "{said}, a redirect, which is not followed"
            )));
        }
        _ => return Err(Failure::Refused(said)),
    }
    let mut kept = serde_json::Map::new();
    for (name, place) in save {
        let found = place.split('.').try_fold(&answer.body, |value, part| {
            value
                .get(part)
                .or_else(|| value.get(part.parse::<usize>().ok()?))
        });
        match found {
            // Left out, so that a condition can ask whether it "exists".
            None | Some(Value::Null) => {}
            Some(Value::Array(_) | Value::Object(_)) => {
                return Err(Failure::Refused(format!(
                    "{said}, but {place} is not a single value"
                )));
            }
            Some(value) if value.to_string().len() > MAX_KEPT => {
                return Err(Failure::Refused(format!("{said}, but {place} is too long")));
            }
            Some(value) => {
                kept.insert(name.clone(), value.clone());
            }
        }
    }
    let names: Vec<_> = kept.keys().map(String::as_str).collect();
    let detail = match names.is_empty() {
        true => said,
        false => format!("{said}; kept: {}", names.join(", ")),
    };
    Ok((detail, (!kept.is_empty()).then_some(Value::Object(kept))))
}

/// Record a step and line up what comes after it. `false` if the lease was
/// lost, in which case nothing must be committed.
async fn finish_step(
    conn: &mut PgConnection,
    run: &Claimed,
    node: &FlowNode,
    outcome: StepOutcome,
    values: Option<Value>,
    started_at: Timestamp,
) -> Result<bool, ApiError> {
    let after = After::new(&run.definition, &run.pending, &outcome);
    // A run that was canceled during the step stays canceled, but the log
    // has to show what was still done.
    let updated = sqlx::query(
        "UPDATE runs SET
             status = CASE WHEN status = 'canceled' THEN status ELSE $3 END,
             error = CASE WHEN status = 'canceled' THEN error ELSE $4 END,
             finished_at = CASE WHEN status = 'canceled' THEN finished_at ELSE $5 END,
             pending = $6, steps = steps + 1, attempts = 0, last_error = NULL, next_at = $7,
             lease = NULL, leased_until = NULL,
             input = CASE WHEN $8::jsonb IS NULL THEN input
                 WHEN jsonb_typeof(input) = 'object' THEN input || $8 ELSE $8 END
         WHERE id = $1 AND lease = $2",
    )
    .bind(run.id)
    .bind(run.lease)
    .bind(after.status.name())
    .bind(&after.error)
    .bind(after.finished_at.map(|at| at.to_sqlx()))
    .bind(&after.pending)
    .bind(strata_db::now().to_sqlx())
    .bind(values)
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if updated == 0 {
        tracing::warn!(run = %run.id, node = node.id, "step took too long; another engine took over");
        return Ok(false);
    }
    record(conn, run.id, run.steps, node, &outcome, started_at).await?;
    Ok(true)
}

/// Where a run stands after a step.
pub(crate) struct After {
    pub status: RunStatus,
    pub error: Option<String>,
    pub finished_at: Option<Timestamp>,
    pub pending: Vec<String>,
}

impl After {
    /// `pending` still has the node that `outcome` belongs to at its end.
    pub fn new(flow: &FlowDefinition, pending: &[String], outcome: &StepOutcome) -> Self {
        let mut pending = pending.to_vec();
        let node = pending.pop().unwrap_or_default();
        let branch = match outcome {
            StepOutcome::Decided { branch, .. } | StepOutcome::Answered { branch, .. } => {
                Some(branch.as_str())
            }
            _ => None,
        };
        // Depth-first: the edge defined first is followed to its end first.
        pending.extend(flow.after(&node, branch).rev().map(str::to_owned));
        let (status, error) = match outcome {
            // Without the reason, which may tell about the document more
            // than everybody who sees the run should know.
            StepOutcome::Failed { .. } => (
                RunStatus::Failed,
                Some(format!("step {node:?} failed; see its trace entry")),
            ),
            _ if pending.is_empty() => (RunStatus::Completed, None),
            _ => (RunStatus::Running, None),
        };
        Self {
            finished_at: (status != RunStatus::Running).then(strata_db::now),
            status,
            error,
            pending,
        }
    }
}

/// Add a step to the log.
pub(crate) async fn record(
    conn: &mut PgConnection,
    run: Uuid,
    seq: i32,
    node: &FlowNode,
    outcome: &StepOutcome,
    started_at: Timestamp,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO run_steps (run, seq, node, kind, config, outcome, started_at, finished_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(run)
    .bind(seq)
    .bind(&node.id)
    .bind(NodeKind::name(node.kind))
    .bind(&node.config)
    .bind(Jsonb(outcome))
    .bind(started_at.to_sqlx())
    .bind(strata_db::now().to_sqlx())
    .execute(conn)
    .await?;
    Ok(())
}

/// Do everything there is to do right now, one thing after the other.
pub async fn run_until_idle(state: &AppState) -> Result<(), ApiError> {
    while triggers::read_events(state).await?
        || triggers::fire_schedules(state).await?
        || work(state).await?
        || tasks::notify(state).await?
    {}
    Ok(())
}

/// How many steps one engine performs at the same time.
const WORKERS: usize = 4;

/// Do everything that happens by itself — steps, triggers, schedules — until
/// `stop` resolves. Steps in progress are finished first.
pub async fn run_engine(state: Arc<AppState>, stop: impl Future<Output = ()>) {
    let (stopping, stopped) = watch::channel(false);
    let mut jobs = JoinSet::new();
    for _ in 0..WORKERS {
        jobs.spawn(repeat(state.clone(), stopped.clone(), async |state| {
            work(state).await
        }));
    }
    jobs.spawn(repeat(state.clone(), stopped.clone(), async |state| {
        triggers::read_events(state).await
    }));
    jobs.spawn(repeat(state.clone(), stopped.clone(), async |state| {
        tasks::notify(state).await
    }));
    jobs.spawn(repeat(state, stopped, async |state| {
        triggers::fire_schedules(state).await
    }));
    stop.await;
    let _ = stopping.send(true);
    jobs.join_all().await;
}

/// Call `job` again and again: at once as long as it finds something to do,
/// else after two seconds or when there is news, and after problems more and
/// more slowly.
async fn repeat(
    state: Arc<AppState>,
    mut stopped: watch::Receiver<bool>,
    job: impl AsyncFn(&AppState) -> Result<bool, ApiError>,
) {
    const PAUSE: Duration = Duration::from_secs(2);
    let mut problems = 0;
    while !*stopped.borrow_and_update() {
        match job(&state).await {
            Ok(true) => problems = 0,
            Ok(false) => {
                problems = 0;
                tokio::select! {
                    () = tokio::time::sleep(PAUSE) => {}
                    () = state.wake.notified() => {}
                    _ = stopped.changed() => {}
                }
            }
            // Already logged where it occurred.
            Err(_) => {
                problems += 1;
                tokio::select! {
                    () = tokio::time::sleep(PAUSE * 2_u32.pow(problems.min(4))) => {}
                    _ = stopped.changed() => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow() -> FlowDefinition {
        serde_json::from_value(json!({
            "id": Uuid::nil(), "name": "x", "owner": "x",
            "nodes": [
                { "id": "in", "kind": "trigger" },
                { "id": "big?", "kind": "condition" },
                { "id": "first", "kind": "step" },
                { "id": "second", "kind": "step" }
            ],
            "edges": [
                { "from": "in", "to": "big?" },
                { "from": "in", "to": "second" },
                { "from": "big?", "to": "first", "branch": "true" }
            ]
        }))
        .unwrap()
    }

    fn after(pending: &[&str], outcome: StepOutcome) -> After {
        let pending: Vec<_> = pending.iter().map(|&id| id.to_owned()).collect();
        After::new(&flow(), &pending, &outcome)
    }

    fn decided(branch: &str) -> StepOutcome {
        StepOutcome::Decided {
            branch: branch.into(),
            reason: String::new(),
            actual: None,
        }
    }

    #[test]
    fn edges_are_followed_in_order_and_to_their_end() {
        let started = after(&["in"], StepOutcome::Triggered);
        assert_eq!(started.pending, ["second", "big?"]);
        assert_eq!(started.status, RunStatus::Running);
        assert_eq!(
            after(&["second", "big?"], decided("true")).pending,
            ["second", "first"]
        );
        assert_eq!(
            after(&["second", "big?"], decided("false")).pending,
            ["second"]
        );
    }

    #[test]
    fn a_run_ends_with_its_last_node_or_its_first_failure() {
        assert_eq!(
            after(&["big?"], decided("false")).status,
            RunStatus::Completed
        );
        let error = "secret".to_owned();
        let failed = after(&["second", "first"], StepOutcome::Failed { error });
        assert_eq!(failed.status, RunStatus::Failed);
        assert!(failed.finished_at.is_some());
        assert!(!failed.error.unwrap().contains("secret"));
    }

    #[test]
    fn pauses_grow_up_to_an_hour() {
        let seconds: Vec<_> = (0..8).map(|n| pause(n).as_secs()).collect();
        assert_eq!(seconds, [10, 30, 90, 270, 810, 2430, 3600, 3600]);
    }
}
