//! What starts runs without anybody asking: documents being filed or changing
//! status, and schedules (WORKFLOW-04).

use jiff_sqlx::ToSqlx;
use serde_json::json;
use sqlx::PgConnection;
use strata_common::{DocumentEvent, DocumentId};
use uuid::Uuid;

use crate::AppState;
use crate::config::{NodeConfig, Trigger};
use crate::engine::{self, NewRun};
use crate::error::ApiError;
use crate::flow::{FlowDefinition, FlowId, FlowNode};
use crate::flows::{self, StoredFlow};
use crate::server::{Failure, Mandate};

/// Entries of the event feed read at once.
const BATCH: usize = 100;

/// Runs one schedule starts at once.
const MOST_DOCUMENTS: usize = 1000;

/// The triggers of a flow with their settings.
fn triggers(flow: &FlowDefinition) -> impl Iterator<Item = (&FlowNode, Trigger)> {
    flow.nodes
        .iter()
        .filter_map(|node| match NodeConfig::of(node) {
            Ok(NodeConfig::Trigger(trigger)) => Some((node, trigger)),
            _ => None,
        })
}

/// Note when the schedules of a flow fire next, or forget them if it is off.
pub(crate) async fn plan(
    conn: &mut PgConnection,
    flow: &FlowDefinition,
    enabled: bool,
) -> Result<(), ApiError> {
    sqlx::query("DELETE FROM schedules WHERE flow = $1")
        .bind(flow.id.0)
        .execute(&mut *conn)
        .await?;
    if !enabled {
        return Ok(());
    }
    let now = strata_db::now();
    for (node, trigger) in triggers(flow) {
        if let Some(next) = trigger.next_after(now) {
            sqlx::query("INSERT INTO schedules (flow, node, next_at) VALUES ($1, $2, $3)")
                .bind(flow.id.0)
                .bind(&node.id)
                .bind(next.to_sqlx())
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Tell the editors of a flow why a trigger did not do what they may expect.
async fn note_problem(
    conn: &mut PgConnection,
    flow: FlowId,
    node: &str,
    reason: &str,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE flows SET trigger_problem = $2, trigger_problem_at = $3 WHERE id = $1")
        .bind(flow.0)
        .bind(format!("{node}: {reason}"))
        .bind(strata_db::now().to_sqlx())
        .execute(conn)
        .await?;
    Ok(())
}

/// The server could not be asked; the caller tries again later.
fn later(reason: String) -> ApiError {
    tracing::warn!(reason, "triggers have to wait");
    ApiError::ServerUnavailable
}

/// Start the flows that wait for what has happened to documents since the
/// last time. Returns whether there was anything.
///
/// The position in the feed and the runs are saved together: no event is
/// missed or counted twice, whenever the engine stops.
pub async fn read_events(state: &AppState) -> Result<bool, ApiError> {
    let mut tx = state.pool.begin().await?;
    // Another engine is reading.
    let Some(seq): Option<Option<i64>> =
        sqlx::query_scalar("SELECT seq FROM feed FOR UPDATE SKIP LOCKED")
            .fetch_optional(&mut *tx)
            .await?
    else {
        return Ok(false);
    };
    let after = seq.map(i64::unsigned_abs);
    let feed = match state.server.events(after.unwrap_or(0), BATCH).await {
        Ok(feed) => feed,
        Err(Failure::Temporary(reason) | Failure::NotFound(reason) | Failure::Refused(reason)) => {
            return Err(later(reason));
        }
    };
    // A new engine does not start flows for everything that ever happened.
    // And if the server's database was restored from a backup, its numbers
    // start over.
    if after.is_none_or(|after| after > feed.latest) {
        advance(&mut tx, feed.latest).await?;
        tx.commit().await?;
        return Ok(false);
    }
    if feed.events.is_empty() {
        return Ok(false);
    }

    let flows = flows::enabled(&mut tx).await?;
    for event in &feed.events {
        match starts(state, &mut tx, &flows, event).await? {
            Ok(starts) => {
                for start in starts {
                    start.carry_out(&mut tx, event).await?;
                }
                advance(&mut tx, event.seq).await?;
            }
            // Keep what is done; go on from here next time.
            Err(reason) => {
                tx.commit().await?;
                return Err(later(reason));
            }
        }
    }
    tx.commit().await?;
    state.wake.notify_waiters();
    Ok(true)
}

async fn advance(conn: &mut PgConnection, seq: u64) -> Result<(), ApiError> {
    sqlx::query("UPDATE feed SET seq = $1")
        .bind(seq.cast_signed())
        .execute(conn)
        .await?;
    Ok(())
}

/// A trigger that matched an event.
struct Start<'a> {
    flow: &'a StoredFlow,
    node: String,
    chain: Vec<Uuid>,
    /// Why there will be no run after all.
    problem: Option<String>,
}

/// The triggers `event` sets off. The inner error says why the server could
/// not be asked at the moment.
async fn starts<'a>(
    state: &AppState,
    conn: &mut PgConnection,
    flows: &'a [StoredFlow],
    event: &DocumentEvent,
) -> Result<Result<Vec<Start<'a>>, String>, ApiError> {
    let mut starts = Vec::new();
    let mut chain: Option<Vec<Uuid>> = None;
    for flow in flows {
        for (node, trigger) in triggers(&flow.definition) {
            if !trigger.matches(event) {
                continue;
            }
            let chain = match &chain {
                Some(chain) => chain,
                None => chain.insert(chain_of(conn, event.run).await?),
            };
            let problem = if chain.contains(&flow.definition.id.0) {
                Some("not started, because this flow itself led to the change".to_owned())
            } else {
                match visible(state, flow, event.document).await {
                    Ok(()) => None,
                    Err(Failure::Temporary(reason)) => return Ok(Err(reason)),
                    Err(Failure::NotFound(reason) | Failure::Refused(reason)) => {
                        Some(format!("not started: {reason}"))
                    }
                }
            };
            starts.push(Start {
                flow,
                node: node.id.clone(),
                chain: chain.clone(),
                problem,
            });
        }
    }
    Ok(Ok(starts))
}

/// Whether the person responsible may see the document. If not, a run would
/// only fail, and tell others that there is such a document.
async fn visible(state: &AppState, flow: &StoredFlow, id: DocumentId) -> Result<(), Failure> {
    let person = responsible(flow)?;
    let mandate = Mandate { person, run: None };
    state.server.document(mandate, id).await.map(drop)
}

fn responsible(flow: &StoredFlow) -> Result<&str, Failure> {
    flow.responsible
        .as_deref()
        .ok_or_else(|| Failure::Refused("nobody is responsible for the flow".into()))
}

/// The flows a change goes back to.
async fn chain_of(conn: &mut PgConnection, run: Option<Uuid>) -> Result<Vec<Uuid>, ApiError> {
    let Some(run) = run else {
        return Ok(Vec::new());
    };
    Ok(sqlx::query_scalar("SELECT chain FROM runs WHERE id = $1")
        .bind(run)
        .fetch_optional(conn)
        .await?
        .unwrap_or_default())
}

impl Start<'_> {
    async fn carry_out(
        self,
        conn: &mut PgConnection,
        event: &DocumentEvent,
    ) -> Result<(), ApiError> {
        let flow = self.flow.definition.id;
        if let Some(problem) = &self.problem {
            return note_problem(conn, flow, &self.node, problem).await;
        }
        let mut input = json!({
            "folder": event.folder,
            "doc_type": event.doc_type,
            "by": event.by,
            "at": event.at,
        });
        if let (Some(input), Ok(serde_json::Value::Object(kind))) =
            (input.as_object_mut(), serde_json::to_value(event.kind))
        {
            input.extend(kind);
        }
        engine::start(
            conn,
            NewRun {
                flow,
                version: self.flow.version,
                responsible: self.flow.responsible.as_deref().unwrap_or_default(),
                triggered_by: Some(&event.by),
                trigger_node: &self.node,
                document: Some(event.document),
                input: &input,
                chain: &self.chain,
            },
        )
        .await?;
        Ok(())
    }
}

/// Start what one schedule asks for, if one is due. Returns whether one was.
///
/// A schedule that was missed while no engine was running fires once, not
/// once for every time.
pub async fn fire_schedules(state: &AppState) -> Result<bool, ApiError> {
    let now = strata_db::now();
    let mut tx = state.pool.begin().await?;
    // The flow is locked as well, before its schedule, in the same order as
    // when somebody changes it.
    let due: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT s.flow, s.node FROM flows f JOIN schedules s ON s.flow = f.id
         WHERE s.next_at <= $1 ORDER BY s.next_at LIMIT 1
         FOR UPDATE OF f SKIP LOCKED",
    )
    .bind(now.to_sqlx())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((flow, node)) = due else {
        return Ok(false);
    };
    // Again under the lock: another engine may just have been here.
    let still_due: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM schedules WHERE flow = $1 AND node = $2 AND next_at <= $3)",
    )
    .bind(flow)
    .bind(&node)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await?;
    if !still_due {
        return Ok(true);
    }
    let stored = flows::enabled(&mut tx)
        .await?
        .into_iter()
        .find(|stored| stored.definition.id.0 == flow);
    let scheduled = stored.as_ref().and_then(|stored| {
        triggers(&stored.definition).find_map(|(found, trigger)| {
            let next = trigger.next_after(now)?;
            (found.id == node).then_some((stored, trigger, next))
        })
    });
    let Some((stored, trigger, next)) = scheduled else {
        sqlx::query("DELETE FROM schedules WHERE flow = $1 AND node = $2")
            .bind(flow)
            .bind(&node)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(true);
    };

    match documents(state, stored, &trigger).await {
        Ok((documents, problem)) => {
            start_for(&mut tx, stored, &node, &documents).await?;
            if let Some(problem) = problem {
                note_problem(&mut tx, stored.definition.id, &node, &problem).await?;
            }
        }
        Err(Failure::Temporary(reason)) => return Err(later(reason)),
        Err(Failure::NotFound(reason) | Failure::Refused(reason)) => {
            let problem = format!("not started: {reason}");
            note_problem(&mut tx, stored.definition.id, &node, &problem).await?;
        }
    }
    sqlx::query("UPDATE schedules SET next_at = $3 WHERE flow = $1 AND node = $2")
        .bind(flow)
        .bind(&node)
        .bind(next.to_sqlx())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    state.wake.notify_waiters();
    Ok(true)
}

/// What a schedule starts runs for: a single one without a document, or one
/// for each that the responsible person can find. Also a remark if there are
/// too many.
async fn documents(
    state: &AppState,
    flow: &StoredFlow,
    trigger: &Trigger,
) -> Result<(Vec<Option<DocumentId>>, Option<String>), Failure> {
    let Trigger::Schedule { folder, filter, .. } = trigger else {
        return Ok((Vec::new(), None));
    };
    if folder.is_none() && filter.is_none() {
        return Ok((vec![None], None));
    }
    let person = responsible(flow)?;
    let (found, total) = state
        .server
        .search(
            Mandate { person, run: None },
            folder.as_deref(),
            filter.as_deref(),
            MOST_DOCUMENTS,
        )
        .await?;
    let problem = (total > found.len())
        .then(|| format!("started for {} of {total} documents only", found.len()));
    Ok((found.into_iter().map(Some).collect(), problem))
}

async fn start_for(
    conn: &mut PgConnection,
    flow: &StoredFlow,
    node: &str,
    documents: &[Option<DocumentId>],
) -> Result<(), ApiError> {
    // Nobody wants to be asked again every morning for what they have not
    // answered yet.
    let busy: Vec<Uuid> = sqlx::query_scalar(
        "SELECT document FROM runs
         WHERE flow = $1 AND trigger_node = $2 AND document IS NOT NULL
           AND status IN ('running', 'waiting')",
    )
    .bind(flow.definition.id.0)
    .bind(node)
    .fetch_all(&mut *conn)
    .await?;
    for document in documents {
        if document.is_some_and(|document| busy.contains(&document.0)) {
            continue;
        }
        engine::start(
            conn,
            NewRun {
                flow: flow.definition.id,
                version: flow.version,
                responsible: flow.responsible.as_deref().unwrap_or_default(),
                triggered_by: None,
                trigger_node: node,
                document: *document,
                input: &json!({}),
                chain: &[],
            },
        )
        .await?;
    }
    Ok(())
}
