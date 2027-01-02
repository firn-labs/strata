//! Starting, canceling, and reading runs (WORKFLOW-05).
//!
//! Whoever may run a flow may see that and how it ran. What the log says
//! about a document is only for those who may view that document.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use strata_common::{DocumentId, Trustee};
use uuid::Uuid;

use crate::AppState;
use crate::config::{NodeConfig, Trigger};
use crate::engine::{self, NewRun, RunId, RunStatus, StepOutcome};
use crate::error::ApiError;
use crate::flow::{FlowId, FlowLevel};
use crate::flows::{self, MaybeTime};
use crate::identity::Principal;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRequest {
    /// The trigger node to enter the flow through.
    pub trigger: String,
    /// The document the run is about. Steps need one.
    pub document: Option<DocumentId>,
    /// Values for the flow's conditions.
    #[serde(default)]
    pub input: Value,
}

/// One line of a run history.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RunSummary {
    pub id: Uuid,
    pub flow: Uuid,
    /// The version of the flow it runs with.
    pub version: i32,
    /// Whose rights it uses. `None` in runs from before there were any.
    pub responsible: Option<String>,
    /// Whose action started it; `None` for a schedule.
    pub triggered_by: Option<String>,
    pub trigger_node: String,
    #[sqlx(try_from = "String")]
    pub status: RunStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub started_at: Timestamp,
    #[sqlx(try_from = "MaybeTime")]
    pub finished_at: Option<Timestamp>,
    pub steps: i32,
}

/// A run with everything that happened in it.
#[derive(Debug, Serialize)]
pub struct RunDetails {
    #[serde(flatten)]
    pub summary: RunSummary,
    /// The caller may not view the document: it is not named, and input,
    /// reasons, and comments are left out.
    pub withheld: bool,
    pub document: Option<Uuid>,
    pub input: Value,
    /// Failed attempts at the next step so far, and the last reason.
    pub attempts: i32,
    pub last_error: Option<String>,
    /// When the next attempt is due.
    pub next_at: Option<Timestamp>,
    /// Who may decide, while the run waits for an approval.
    pub waiting_for: Vec<Trustee>,
    pub trace: Vec<Step>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Step {
    pub seq: i32,
    pub node: String,
    pub kind: String,
    /// The node's settings at that time.
    pub config: Value,
    #[sqlx(json)]
    pub outcome: StepOutcome,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub started_at: Timestamp,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub finished_at: Timestamp,
}

/// `POST /flows/{id}/runs` — start a flow by hand. The answer is the run as
/// it begins; `GET /runs/{id}` tells how it goes on.
pub async fn start(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
    Json(request): Json<StartRequest>,
) -> Result<(StatusCode, Json<RunSummary>), ApiError> {
    let mut conn = state.pool.acquire().await?;
    let flow = flows::find(&mut conn, &caller, id, FlowLevel::Run).await?;
    drop(conn);
    let not_a_trigger = |reason| ApiError::NotATrigger {
        node: request.trigger.clone(),
        reason,
    };
    let node = flow
        .definition
        .node(&request.trigger)
        .ok_or_else(|| not_a_trigger("the flow has no node with this id"))?;
    match NodeConfig::of(node) {
        Ok(NodeConfig::Trigger(Trigger::Manual {})) => {}
        Ok(NodeConfig::Trigger(_)) => {
            return Err(not_a_trigger("it starts runs by itself, not by hand"));
        }
        _ => return Err(not_a_trigger("only trigger nodes start a run")),
    }
    let off = || ApiError::Conflict("the flow is switched off".into());
    let responsible = flow
        .responsible
        .as_deref()
        .filter(|_| flow.enabled)
        .ok_or_else(off)?;
    // The flow may see more than the caller. Nobody may point it at
    // documents they cannot see themselves.
    if let Some(document) = request.document
        && !state.server.may_view(&caller.credentials, document).await?
    {
        return Err(ApiError::Invalid(format!(
            "there is no document {document}"
        )));
    }

    let mut tx = state.pool.begin().await?;
    let run = engine::start(
        &mut tx,
        NewRun {
            flow: id,
            version: flow.version,
            responsible,
            triggered_by: Some(&caller.actor.user),
            trigger_node: &request.trigger,
            document: request.document,
            input: &request.input,
            chain: &[],
        },
    )
    .await?
    .ok_or_else(off)?;
    let summary = find(&mut tx, run).await?;
    tx.commit().await?;
    state.wake.notify_waiters();
    Ok((StatusCode::CREATED, Json(summary)))
}

async fn find(conn: &mut PgConnection, id: RunId) -> Result<RunSummary, ApiError> {
    sqlx::query_as("SELECT * FROM runs WHERE id = $1")
        .bind(id.0)
        .fetch_optional(conn)
        .await?
        .ok_or(ApiError::RunNotFound(id))
}

/// A run of a flow for which the caller has at least `level`.
async fn find_for(
    conn: &mut PgConnection,
    caller: &Principal,
    id: RunId,
    level: FlowLevel,
) -> Result<RunSummary, ApiError> {
    let run = find(conn, id).await?;
    match flows::find(conn, caller, FlowId(run.flow), level).await {
        Ok(_) => Ok(run),
        Err(ApiError::FlowNotFound(_)) => Err(ApiError::RunNotFound(id)),
        Err(error) => Err(error),
    }
}

#[derive(Debug, Deserialize)]
pub struct RunsQuery {
    /// Only runs with this status.
    pub status: Option<RunStatus>,
    /// Only runs started before this one, for the next page.
    pub before: Option<Uuid>,
    /// Default 50, at most 200.
    pub limit: Option<i64>,
}

/// `GET /flows/{id}/runs` — this flow's run history, newest first.
pub async fn list_for_flow(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
    Query(query): Query<RunsQuery>,
) -> Result<Json<Vec<RunSummary>>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    flows::find(&mut conn, &caller, id, FlowLevel::Run).await?;
    let runs = sqlx::query_as(
        "SELECT * FROM runs
         WHERE flow = $1 AND ($2::text IS NULL OR status = $2)
           AND ($3::uuid IS NULL OR seq < (SELECT seq FROM runs WHERE id = $3))
         ORDER BY seq DESC LIMIT $4",
    )
    .bind(id.0)
    .bind(query.status.map(RunStatus::name))
    .bind(query.before)
    .bind(query.limit.unwrap_or(50).clamp(1, 200))
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(runs))
}

#[derive(sqlx::FromRow)]
struct Progress {
    document: Option<Uuid>,
    input: Value,
    attempts: i32,
    last_error: Option<String>,
    #[sqlx(try_from = "MaybeTime")]
    next_at: Option<Timestamp>,
}

/// `GET /runs/{id}` — one run with every step taken.
pub async fn show(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<RunId>,
) -> Result<Json<RunDetails>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let summary = find_for(&mut conn, &caller, id, FlowLevel::Run).await?;
    let progress: Progress = sqlx::query_as(
        "SELECT document, input, attempts, last_error, next_at FROM runs WHERE id = $1",
    )
    .bind(id.0)
    .fetch_one(&mut *conn)
    .await?;
    let mut trace: Vec<Step> =
        sqlx::query_as("SELECT * FROM run_steps WHERE run = $1 ORDER BY seq")
            .bind(id.0)
            .fetch_all(&mut *conn)
            .await?;
    let waiting_for: Option<sqlx::types::Json<Vec<Trustee>>> = sqlx::query_scalar(
        "SELECT assignees || CASE WHEN due_at < now() THEN escalate_to ELSE '[]' END
         FROM tasks WHERE run = $1 AND closed_at IS NULL",
    )
    .bind(id.0)
    .fetch_optional(&mut *conn)
    .await?;
    drop(conn);

    let withheld = match progress.document {
        Some(document) => {
            let document = DocumentId(document);
            !state.server.may_view(&caller.credentials, document).await?
        }
        None => false,
    };
    if withheld {
        for step in &mut trace {
            step.outcome.withhold();
        }
    }
    let next_at = progress
        .next_at
        .filter(|_| progress.attempts > 0 && summary.status == RunStatus::Running);
    Ok(Json(RunDetails {
        summary,
        withheld,
        document: progress.document.filter(|_| !withheld),
        input: match withheld {
            true => Value::Null,
            false => progress.input,
        },
        attempts: progress.attempts,
        last_error: progress.last_error.filter(|_| !withheld),
        next_at,
        waiting_for: waiting_for.map(|who| who.0).unwrap_or_default(),
        trace,
    }))
}

impl StepOutcome {
    /// Keep only what happened, not why.
    fn withhold(&mut self) {
        let withheld = || "withheld, because you may not view the document".to_owned();
        match self {
            StepOutcome::Triggered => {}
            StepOutcome::Executed { detail } => *detail = None,
            StepOutcome::Decided { reason, actual, .. } => {
                *reason = withheld();
                *actual = None;
            }
            StepOutcome::Answered { comment, .. } => *comment = None,
            StepOutcome::Failed { error } => *error = withheld(),
        }
    }
}

/// `POST /runs/{id}/cancel` — stop a run that has not finished. For those who
/// may edit the flow.
pub async fn cancel(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<RunId>,
) -> Result<Json<RunSummary>, ApiError> {
    let mut tx = state.pool.begin().await?;
    find_for(&mut tx, &caller, id, FlowLevel::Edit).await?;
    let reason = format!("canceled by {}", caller.actor.user);
    if stop(&mut tx, Some(id.0), None, &reason).await? == 0 {
        return Err(ApiError::Conflict("the run has already finished".into()));
    }
    let run = find(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(run))
}

/// Cancel every unfinished run of a flow.
pub(crate) async fn cancel_all(
    conn: &mut PgConnection,
    flow: FlowId,
    reason: &str,
) -> Result<(), ApiError> {
    stop(conn, None, Some(flow.0), reason).await.map(drop)
}

/// Cancel one run, or those of one flow. A step that is being performed right
/// now still ends up in the log: its lease stays.
async fn stop(
    conn: &mut PgConnection,
    run: Option<Uuid>,
    flow: Option<Uuid>,
    reason: &str,
) -> Result<usize, ApiError> {
    let now = strata_db::now().to_sqlx();
    let stopped: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE runs SET status = 'canceled', error = $3, finished_at = $4
         WHERE (id = $1 OR flow = $2) AND status IN ('running', 'waiting') RETURNING id",
    )
    .bind(run)
    .bind(flow)
    .bind(reason)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query("UPDATE tasks SET closed_at = $2 WHERE run = ANY($1) AND closed_at IS NULL")
        .bind(&stopped)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(stopped.len())
}
