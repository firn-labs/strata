//! What people are asked to decide (WORKFLOW-04).
//!
//! An approval puts its run on hold and opens a task. Any one of those asked
//! decides, the first answer counts, and the run goes on along the branch
//! that belongs to it. They are told when a task is new and when it is
//! overdue.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{Actor, DocumentId, NewNotification, NotificationKind, Trustee};
use uuid::Uuid;

use crate::AppState;
use crate::config::{Approval, NodeConfig};
use crate::engine::{self, After, StepOutcome};
use crate::error::ApiError;
use crate::flow::{FlowDefinition, FlowNode};
use crate::flows::MaybeTime;
use crate::identity::Principal;
use crate::server::Failure;

/// Ask the people an approval names.
pub(crate) async fn open(
    conn: &mut PgConnection,
    run: Uuid,
    flow: Uuid,
    document: Option<Uuid>,
    node: &FlowNode,
) -> Result<(), ApiError> {
    let Ok(NodeConfig::Approval(approval)) = NodeConfig::of(node) else {
        // The engine has just read it as one.
        return Err(ApiError::Invalid(format!("{:?} asks nobody", node.id)));
    };
    let Approval {
        assignees,
        instructions,
        due_days,
        escalate_to,
    } = approval;
    let now = strata_db::now();
    let due_at = due_days.map(|days| now + SignedDuration::from_hours(24 * i64::from(days)));
    sqlx::query(
        "INSERT INTO tasks (id, run, flow, node, document, instructions, assignees, escalate_to,
             created_at, due_at, notify_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(run)
    .bind(flow)
    .bind(&node.id)
    .bind(document)
    .bind(instructions)
    .bind(Jsonb(assignees))
    .bind(Jsonb(escalate_to))
    .bind(now.to_sqlx())
    .bind(due_at.map(|at| at.to_sqlx()))
    .execute(conn)
    .await?;
    Ok(())
}

/// A task somebody has to be told about.
#[derive(sqlx::FromRow)]
struct Untold {
    id: Uuid,
    flow_name: String,
    document: Option<Uuid>,
    instructions: String,
    #[sqlx(json)]
    assignees: Vec<Trustee>,
    #[sqlx(json)]
    escalate_to: Vec<Trustee>,
    #[sqlx(try_from = "MaybeTime")]
    due_at: Option<Timestamp>,
    notify_attempts: i32,
}

/// Tell those concerned about one task that is new or overdue. Returns
/// whether there was one. Trouble with this never holds up the run.
///
/// The server tells nobody the same thing twice, so an interruption at any
/// point is no problem.
pub async fn notify(state: &AppState) -> Result<bool, ApiError> {
    let now = strata_db::now();
    let untold: Option<Untold> = sqlx::query_as(
        "UPDATE tasks t SET notify_at = $2
         FROM runs r JOIN flow_versions v ON v.flow = r.flow AND v.version = r.version
         WHERE r.id = t.run AND t.id = (
             SELECT id FROM tasks WHERE closed_at IS NULL AND notify_at <= $1
             ORDER BY notify_at LIMIT 1 FOR UPDATE SKIP LOCKED)
         RETURNING t.*, v.definition ->> 'name' AS flow_name",
    )
    .bind(now.to_sqlx())
    .bind((now + SignedDuration::from_mins(5)).to_sqlx())
    .fetch_optional(&state.pool)
    .await?;
    let Some(task) = untold else {
        return Ok(false);
    };
    let news = |kind, to: &[Trustee], occasion: &str| NewNotification {
        to: to.to_vec(),
        kind,
        subject: task.flow_name.clone(),
        text: task.instructions.chars().take(4000).collect(),
        document: task.document.map(DocumentId),
        task: Some(task.id),
        key: format!("task:{}:{occasion}", task.id),
    };
    let overdue = task.due_at.is_some_and(|due| due <= now);
    let told = async {
        if !overdue {
            let news = news(NotificationKind::Task, &task.assignees, "new");
            return state.server.notify(None, &news).await.map(drop);
        }
        // With the same key: those who are in both hear it once.
        let reminder = news(NotificationKind::TaskOverdue, &task.assignees, "overdue");
        state.server.notify(None, &reminder).await?;
        if !task.escalate_to.is_empty() {
            let call = news(
                NotificationKind::TaskEscalated,
                &task.escalate_to,
                "overdue",
            );
            state.server.notify(None, &call).await?;
        }
        Ok(())
    }
    .await;
    let (again, attempts) = match told {
        Err(Failure::Temporary(reason)) => {
            tracing::warn!(task = %task.id, reason, "cannot tell anybody about a task yet");
            let pause = engine::pause(task.notify_attempts);
            (Some(now + pause), task.notify_attempts + 1)
        }
        told => {
            if let Err(Failure::NotFound(reason) | Failure::Refused(reason)) = told {
                tracing::error!(task = %task.id, reason, "cannot tell anybody about a task");
            }
            (task.due_at.filter(|_| !overdue), 0)
        }
    };
    sqlx::query("UPDATE tasks SET notify_at = $2, notify_attempts = $3 WHERE id = $1")
        .bind(task.id)
        .bind(again.map(|at| at.to_sqlx()))
        .bind(attempts)
        .execute(&state.pool)
        .await?;
    Ok(attempts == 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Decision {
    Approved,
    Rejected,
}

impl Decision {
    fn name(self) -> &'static str {
        match self {
            Decision::Approved => "approved",
            Decision::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Task {
    pub id: Uuid,
    pub run: Uuid,
    pub flow: Uuid,
    pub flow_name: String,
    pub node: String,
    pub document: Option<Uuid>,
    pub instructions: String,
    #[sqlx(json)]
    pub assignees: Vec<Trustee>,
    #[sqlx(json)]
    pub escalate_to: Vec<Trustee>,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub created_at: Timestamp,
    #[sqlx(try_from = "MaybeTime")]
    pub due_at: Option<Timestamp>,
    /// Open and past its date; `escalate_to` may decide as well.
    #[sqlx(skip)]
    pub overdue: bool,
    pub decision: Option<Decision>,
    pub decided_by: Option<String>,
    #[sqlx(try_from = "MaybeTime")]
    pub decided_at: Option<Timestamp>,
    pub comment: Option<String>,
    /// Without a decision if the run was canceled.
    #[sqlx(try_from = "MaybeTime")]
    pub closed_at: Option<Timestamp>,
}

macro_rules! select_tasks {
    ($tail:literal) => {
        concat!(
            "SELECT t.*, v.definition ->> 'name' AS flow_name
             FROM tasks t JOIN runs r ON r.id = t.run
             JOIN flow_versions v ON v.flow = r.flow AND v.version = r.version ",
            $tail
        )
    };
}

impl Task {
    fn at(mut self, now: Timestamp) -> Self {
        let until = self.closed_at.unwrap_or(now);
        self.overdue = self.due_at.is_some_and(|due| due <= until);
        self
    }

    /// Whether the task is, or was, for this person.
    fn concerns(&self, actor: &Actor) -> bool {
        actor.matches_any(&self.assignees, false)
            || (self.overdue && actor.matches_any(&self.escalate_to, false))
    }
}

/// `GET /tasks` — what the caller is asked to decide, the most urgent first.
pub async fn mine(
    State(state): State<Arc<AppState>>,
    caller: Principal,
) -> Result<Json<Vec<Task>>, ApiError> {
    let tasks: Vec<Task> = sqlx::query_as(select_tasks!(
        "WHERE t.closed_at IS NULL ORDER BY t.due_at NULLS LAST, t.created_at, t.id"
    ))
    .fetch_all(&state.pool)
    .await?;
    let now = strata_db::now();
    Ok(Json(
        tasks
            .into_iter()
            .map(|task| task.at(now))
            .filter(|task| task.concerns(&caller.actor))
            .collect(),
    ))
}

async fn find(conn: &mut PgConnection, caller: &Principal, id: Uuid) -> Result<Task, ApiError> {
    let task: Option<Task> = sqlx::query_as(select_tasks!("WHERE t.id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await?;
    task.map(|task| task.at(strata_db::now()))
        .filter(|task| task.concerns(&caller.actor))
        .ok_or(ApiError::TaskNotFound(id))
}

/// `GET /tasks/{id}` — one of the caller's tasks, also when it is closed.
pub async fn show(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<Task>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    find(&mut conn, &caller, id).await.map(Json)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub decision: Decision,
    pub comment: Option<String>,
}

/// What is needed of a run to let it go on.
#[derive(sqlx::FromRow)]
struct Waiting {
    status: String,
    pending: Vec<String>,
    steps: i32,
    #[sqlx(json)]
    definition: FlowDefinition,
}

/// `POST /tasks/{id}/decision` — approve or reject. `409` if somebody else
/// was first, or the run was canceled.
pub async fn decide(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<Uuid>,
    Json(answer): Json<Answer>,
) -> Result<Json<Task>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let task = find(&mut tx, &caller, id).await?;
    // Everybody who changes a waiting run locks it first, so what follows
    // happens once.
    let run: Waiting = sqlx::query_as(
        "SELECT r.status, r.pending, r.steps, v.definition
         FROM runs r JOIN flow_versions v ON v.flow = r.flow AND v.version = r.version
         WHERE r.id = $1 FOR UPDATE OF r",
    )
    .bind(task.run)
    .fetch_one(&mut *tx)
    .await?;
    let task = find(&mut tx, &caller, id).await?;
    if task.closed_at.is_some() || run.status != "waiting" {
        return Err(ApiError::Conflict(match &task.decided_by {
            Some(person) => format!("{person} has already decided"),
            None => "the run was canceled".into(),
        }));
    }
    let node = run
        .definition
        .node(&task.node)
        .ok_or(ApiError::TaskNotFound(id))?;

    let comment = answer
        .comment
        .map(|comment| comment.trim().to_owned())
        .filter(|comment| !comment.is_empty());
    let now = strata_db::now();
    sqlx::query(
        "UPDATE tasks SET decision = $2, decided_by = $3, decided_at = $4, comment = $5,
             closed_at = $4
         WHERE id = $1",
    )
    .bind(id)
    .bind(answer.decision)
    .bind(&caller.actor.user)
    .bind(now.to_sqlx())
    .bind(&comment)
    .execute(&mut *tx)
    .await?;

    let outcome = StepOutcome::Answered {
        branch: answer.decision.name().into(),
        by: caller.actor.user.clone(),
        comment,
    };
    let after = After::new(&run.definition, &run.pending, &outcome);
    sqlx::query(
        "UPDATE runs SET status = $2, error = $3, finished_at = $4, pending = $5,
             steps = steps + 1, next_at = $6
         WHERE id = $1",
    )
    .bind(task.run)
    .bind(after.status.name())
    .bind(&after.error)
    .bind(after.finished_at.map(|at| at.to_sqlx()))
    .bind(&after.pending)
    .bind(now.to_sqlx())
    .execute(&mut *tx)
    .await?;
    engine::record(
        &mut tx,
        task.run,
        run.steps,
        node,
        &outcome,
        task.created_at,
    )
    .await?;
    let task = find(&mut tx, &caller, id).await?;
    tx.commit().await?;
    state.wake.notify_waiters();
    Ok(Json(task))
}
