//! Creating, changing, and sharing flows (WORKFLOW-01, WORKFLOW-03).
//!
//! The visual editor saves its JSON graph here; the engine executes exactly
//! what is stored (WORKFLOW-06). Every change is a new version, and runs
//! finish with the version they started with.
//!
//! A flow uses the rights of one person, the one responsible for it. That is
//! whoever last changed what it does. Somebody who may edit a flow can
//! therefore never make it do anything they could not do themselves.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Jsonb;
use sqlx::{PgConnection, PgPool};
use strata_common::Trustee;

use crate::AppState;
use crate::config::{Action, NodeConfig};
use crate::error::ApiError;
use crate::flow::{FlowAccess, FlowDefinition, FlowEdge, FlowId, FlowLevel, FlowNode};
use crate::identity::Principal;
use crate::{runs, triggers};

/// A flow in its current version.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct StoredFlow {
    #[sqlx(json)]
    pub definition: FlowDefinition,
    pub version: i32,
    pub enabled: bool,
    #[sqlx(json)]
    pub access: FlowAccess,
    pub responsible: Option<String>,
    trigger_problem: Option<String>,
    #[sqlx(try_from = "MaybeTime")]
    trigger_problem_at: Option<Timestamp>,
    saved_by: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    saved_at: Timestamp,
}

/// A nullable time column.
#[derive(sqlx::Type)]
#[sqlx(transparent)]
pub(crate) struct MaybeTime(Option<jiff_sqlx::Timestamp>);

impl From<MaybeTime> for Option<Timestamp> {
    fn from(time: MaybeTime) -> Self {
        time.0.map(|time| time.to_jiff())
    }
}

macro_rules! select_flows {
    ($tail:literal) => {
        concat!(
            "SELECT v.definition, f.version, f.enabled, f.access, v.responsible,
                    f.trigger_problem, f.trigger_problem_at, v.saved_by, v.saved_at
             FROM flows f JOIN flow_versions v ON v.flow = f.id AND v.version = f.version
             WHERE f.deleted_at IS NULL ",
            $tail
        )
    };
}

impl StoredFlow {
    /// What the caller may do. Administrators manage every flow. That does
    /// not open any documents: what they change runs with their own rights.
    pub fn level(&self, caller: &Principal) -> Option<FlowLevel> {
        if caller.administrator {
            return Some(FlowLevel::Edit);
        }
        self.access.level(&caller.actor)
    }
}

/// A flow the caller has at least `level` for.
pub(crate) async fn find(
    conn: &mut PgConnection,
    caller: &Principal,
    id: FlowId,
    level: FlowLevel,
) -> Result<StoredFlow, ApiError> {
    let flow: StoredFlow = sqlx::query_as(select_flows!("AND f.id = $1"))
        .bind(id.0)
        .fetch_optional(conn)
        .await?
        .ok_or(ApiError::FlowNotFound(id))?;
    match flow.level(caller) {
        None => Err(ApiError::FlowNotFound(id)),
        Some(granted) if granted < level => Err(ApiError::NotAllowed(
            "you may run this flow, but not change it",
        )),
        Some(_) => Ok(flow),
    }
}

/// [`find`] for editing; others wait until the transaction ends.
async fn lock(
    conn: &mut PgConnection,
    caller: &Principal,
    id: FlowId,
) -> Result<StoredFlow, ApiError> {
    sqlx::query("SELECT 1 FROM flows WHERE id = $1 FOR UPDATE")
        .bind(id.0)
        .execute(&mut *conn)
        .await?;
    find(conn, caller, id, FlowLevel::Edit).await
}

/// Every flow that is on.
pub(crate) async fn enabled(conn: &mut PgConnection) -> Result<Vec<StoredFlow>, ApiError> {
    Ok(sqlx::query_as(select_flows!("AND f.enabled ORDER BY f.id"))
        .fetch_all(conn)
        .await?)
}

/// The flows the caller may see, by name, then id — a stable order.
pub(crate) async fn visible(
    pool: &PgPool,
    caller: &Principal,
) -> Result<Vec<StoredFlow>, ApiError> {
    let mut flows: Vec<StoredFlow> = sqlx::query_as(select_flows!("")).fetch_all(pool).await?;
    flows.retain(|flow| flow.level(caller).is_some());
    // Sorted here, not in SQL: the result must not depend on the collation
    // the database happens to use.
    flows.sort_by(|a, b| {
        let (a, b) = (&a.definition, &b.definition);
        a.name.cmp(&b.name).then_with(|| a.id.0.cmp(&b.id.0))
    });
    Ok(flows)
}

/// Add a version and make it the current one. Its number continues from
/// those the flow ever had.
pub(crate) async fn store_version(
    conn: &mut PgConnection,
    flow: &FlowDefinition,
    responsible: Option<&str>,
    saved_by: &str,
) -> Result<(), ApiError> {
    let version: i32 = sqlx::query_scalar(
        "INSERT INTO flow_versions (flow, version, definition, responsible, saved_by, saved_at)
         SELECT $1, COALESCE(MAX(version), 0) + 1, $2, $3, $4, $5
         FROM flow_versions WHERE flow = $1
         RETURNING version",
    )
    .bind(flow.id.0)
    .bind(Jsonb(flow))
    .bind(responsible)
    .bind(saved_by)
    .bind(strata_db::now().to_sqlx())
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE flows SET version = $2, trigger_problem = NULL, trigger_problem_at = NULL
         WHERE id = $1",
    )
    .bind(flow.id.0)
    .bind(version)
    .execute(conn)
    .await?;
    Ok(())
}

/// Whom a flow asks or tells something.
fn people(flow: &FlowDefinition) -> Vec<Trustee> {
    flow.nodes
        .iter()
        .filter_map(|node| match NodeConfig::of(node) {
            Ok(NodeConfig::Approval(approval)) => Some(approval.people().cloned().collect()),
            Ok(NodeConfig::Step(Action::Notify { to, .. })) => Some(to),
            _ => None,
        })
        .flat_map(|people: Vec<_>| people)
        .collect()
}

fn connections(flow: &FlowDefinition) -> Vec<String> {
    flow.nodes
        .iter()
        .filter_map(|node| match NodeConfig::of(node) {
            Ok(NodeConfig::Step(Action::Call { connection, .. })) => Some(connection),
            _ => None,
        })
        .collect()
}

async fn check(
    state: &AppState,
    caller: &Principal,
    flow: &FlowDefinition,
) -> Result<(), ApiError> {
    let problems = flow.problems();
    if !problems.is_empty() {
        return Err(ApiError::InvalidFlow(problems));
    }
    let server = &state.server;
    server
        .check_connections(&caller.credentials, &connections(flow))
        .await?;
    server
        .check_trustees(&caller.credentials, people(flow).iter())
        .await
}

/// A flow as one caller sees it.
#[derive(Debug, Serialize)]
pub struct FlowView {
    #[serde(flatten)]
    pub definition: FlowDefinition,
    pub version: i32,
    /// Whether it can run at all, started by hand or by its triggers.
    pub enabled: bool,
    /// Whose rights it uses.
    pub responsible: Option<String>,
    pub saved_by: String,
    pub saved_at: Timestamp,
    pub level: FlowLevel,
    /// For those who may edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<FlowAccess>,
    /// Why a trigger last did not start anything, since the last change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger_problem: Option<TriggerProblem>,
    /// What keeps an imported flow from being switched on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TriggerProblem {
    pub at: Timestamp,
    pub reason: String,
}

impl FlowView {
    fn new(flow: StoredFlow, level: FlowLevel) -> Self {
        Self {
            problems: flow.definition.problems(),
            definition: flow.definition,
            version: flow.version,
            enabled: flow.enabled,
            responsible: flow.responsible,
            saved_by: flow.saved_by,
            saved_at: flow.saved_at,
            level,
            access: (level == FlowLevel::Edit).then_some(flow.access),
            trigger_problem: flow
                .trigger_problem_at
                .zip(flow.trigger_problem)
                .map(|(at, reason)| TriggerProblem { at, reason }),
        }
    }
}

/// A definition as submitted by the editor: the engine assigns the id.
#[derive(Debug, Deserialize)]
pub struct NewFlow {
    pub name: String,
    /// Department or team the flow belongs to; defaults to the caller.
    pub owner: Option<String>,
    pub nodes: Vec<FlowNode>,
    #[serde(default)]
    pub edges: Vec<FlowEdge>,
    /// Who may run and edit it. Default: only the caller.
    pub access: Option<FlowAccess>,
    /// Switch it on right away.
    #[serde(default)]
    pub enabled: bool,
}

/// `POST /flows` — create a flow. The caller becomes responsible for it.
pub async fn create(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Json(new): Json<NewFlow>,
) -> Result<(StatusCode, Json<FlowView>), ApiError> {
    let user = &caller.actor.user;
    let flow = FlowDefinition {
        id: FlowId::new(),
        name: new.name,
        owner: new.owner.unwrap_or_else(|| user.clone()),
        nodes: new.nodes,
        edges: new.edges,
    };
    check(&state, &caller, &flow).await?;
    let access = match new.access {
        Some(access) => {
            let server = &state.server;
            server
                .check_trustees(&caller.credentials, access.trustees())
                .await?;
            access
        }
        None => FlowAccess {
            edit: vec![Trustee::User(user.clone())],
            ..FlowAccess::default()
        },
    };

    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO flows (id, version, enabled, access) VALUES ($1, 1, $2, $3)")
        .bind(flow.id.0)
        .bind(new.enabled)
        .bind(Jsonb(&access))
        .execute(&mut *tx)
        .await?;
    store_version(&mut tx, &flow, Some(user), user).await?;
    triggers::plan(&mut tx, &flow, new.enabled).await?;
    let view = reload(&mut tx, flow.id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// A flow after its editor changed it.
async fn reload(conn: &mut PgConnection, id: FlowId) -> Result<FlowView, ApiError> {
    let flow = sqlx::query_as(select_flows!("AND f.id = $1"))
        .bind(id.0)
        .fetch_one(conn)
        .await?;
    Ok(FlowView::new(flow, FlowLevel::Edit))
}

/// `GET /flows` — the flows the caller may run or edit.
pub async fn list(
    State(state): State<Arc<AppState>>,
    caller: Principal,
) -> Result<Json<Vec<FlowView>>, ApiError> {
    let flows = visible(&state.pool, &caller).await?;
    Ok(Json(
        flows
            .into_iter()
            .filter_map(|flow| {
                let level = flow.level(&caller)?;
                Some(FlowView::new(flow, level))
            })
            .collect(),
    ))
}

/// `GET /flows/{id}` — one flow.
pub async fn show(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
) -> Result<Json<FlowView>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let flow = find(&mut conn, &caller, id, FlowLevel::Run).await?;
    let level = flow.level(&caller).unwrap_or(FlowLevel::Run);
    Ok(Json(FlowView::new(flow, level)))
}

#[derive(Debug, Deserialize)]
pub struct ChangedFlow {
    /// The version the changes were made to.
    pub version: i32,
    pub name: String,
    pub owner: String,
    pub nodes: Vec<FlowNode>,
    pub edges: Vec<FlowEdge>,
}

/// `PUT /flows/{id}` — save a new version. `409` if somebody else saved one
/// since. Whoever changes what the flow does becomes responsible for it.
pub async fn update(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
    Json(body): Json<ChangedFlow>,
) -> Result<Json<FlowView>, ApiError> {
    let changed = FlowDefinition {
        id,
        name: body.name,
        owner: body.owner,
        nodes: body.nodes,
        edges: body.edges,
    };
    // Rights first: nobody should learn from the answer what is wrong with a
    // flow they cannot see.
    let mut conn = state.pool.acquire().await?;
    find(&mut conn, &caller, id, FlowLevel::Edit).await?;
    drop(conn);
    check(&state, &caller, &changed).await?;

    let user = &caller.actor.user;
    let mut tx = state.pool.begin().await?;
    let current = lock(&mut tx, &caller, id).await?;
    if current.version != body.version {
        return Err(ApiError::Conflict(format!(
            "{} has saved version {} in the meantime",
            current.saved_by, current.version
        )));
    }
    if changed != current.definition {
        let before = &current.definition;
        let same = (&changed.nodes, &changed.edges) == (&before.nodes, &before.edges);
        let responsible = match &current.responsible {
            Some(person) if same => person,
            _ => user,
        };
        store_version(&mut tx, &changed, Some(responsible), user).await?;
        if !same {
            triggers::plan(&mut tx, &changed, current.enabled).await?;
        }
    }
    let view = reload(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(view))
}

/// `PUT /flows/{id}/responsible` — take on a flow as it is, for example
/// because the person responsible has left.
pub async fn take_over(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
) -> Result<Json<FlowView>, ApiError> {
    let user = &caller.actor.user;
    let mut tx = state.pool.begin().await?;
    let flow = lock(&mut tx, &caller, id).await?;
    if flow.responsible.as_ref() != Some(user) {
        store_version(&mut tx, &flow.definition, Some(user), user).await?;
    }
    let view = reload(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(view))
}

/// `PUT /flows/{id}/enabled` — switch a flow on (`true`) or off (`false`).
/// Runs that have started go on either way. Whoever switches on a flow that
/// nobody is responsible for, such as an imported one, takes it on.
pub async fn set_enabled(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
    Json(enabled): Json<bool>,
) -> Result<Json<FlowView>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let flow = find(&mut conn, &caller, id, FlowLevel::Edit).await?;
    drop(conn);
    if enabled {
        check(&state, &caller, &flow.definition).await?;
    }

    let user = &caller.actor.user;
    let mut tx = state.pool.begin().await?;
    let current = lock(&mut tx, &caller, id).await?;
    if enabled && current.version != flow.version {
        return Err(ApiError::Conflict(format!(
            "{} has just changed this flow",
            current.saved_by
        )));
    }
    if enabled && current.responsible.is_none() {
        store_version(&mut tx, &current.definition, Some(user), user).await?;
    }
    if enabled != current.enabled {
        sqlx::query(
            "UPDATE flows SET enabled = $2, trigger_problem = NULL, trigger_problem_at = NULL
             WHERE id = $1",
        )
        .bind(id.0)
        .bind(enabled)
        .execute(&mut *tx)
        .await?;
        triggers::plan(&mut tx, &current.definition, enabled).await?;
    }
    let view = reload(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(view))
}

/// `PUT /flows/{id}/access` — set who may run and edit the flow.
pub async fn set_access(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
    Json(access): Json<FlowAccess>,
) -> Result<Json<FlowView>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    find(&mut conn, &caller, id, FlowLevel::Edit).await?;
    drop(conn);
    state
        .server
        .check_trustees(&caller.credentials, access.trustees())
        .await?;
    let mut tx = state.pool.begin().await?;
    lock(&mut tx, &caller, id).await?;
    sqlx::query("UPDATE flows SET access = $2 WHERE id = $1")
        .bind(id.0)
        .bind(Jsonb(&access))
        .execute(&mut *tx)
        .await?;
    let view = reload(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(view))
}

/// `DELETE /flows/{id}` — delete a flow and cancel its unfinished runs. The
/// log of its runs stays in the database.
pub async fn delete(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let flow = lock(&mut tx, &caller, id).await?;
    triggers::plan(&mut tx, &flow.definition, false).await?;
    sqlx::query("UPDATE flows SET deleted_at = $2, enabled = FALSE WHERE id = $1")
        .bind(id.0)
        .bind(strata_db::now().to_sqlx())
        .execute(&mut *tx)
        .await?;
    let reason = format!("{} deleted the flow", caller.actor.user);
    runs::cancel_all(&mut tx, id, &reason).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// One line of a flow's history.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct FlowVersion {
    pub version: i32,
    pub responsible: Option<String>,
    pub saved_by: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub saved_at: Timestamp,
}

/// `GET /flows/{id}/versions` — every version, newest first.
pub async fn versions(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
) -> Result<Json<Vec<FlowVersion>>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    find(&mut conn, &caller, id, FlowLevel::Run).await?;
    let versions = sqlx::query_as(
        "SELECT version, responsible, saved_by, saved_at FROM flow_versions
         WHERE flow = $1 ORDER BY version DESC",
    )
    .bind(id.0)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(versions))
}

/// `GET /flows/{id}/versions/{version}` — what the flow was in a version.
pub async fn show_version(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path((id, version)): Path<(FlowId, i32)>,
) -> Result<Json<FlowDefinition>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    find(&mut conn, &caller, id, FlowLevel::Run).await?;
    sqlx::query_scalar("SELECT definition FROM flow_versions WHERE flow = $1 AND version = $2")
        .bind(id.0)
        .bind(version)
        .fetch_optional(&mut *conn)
        .await?
        .map(|Jsonb(definition)| Json(definition))
        .ok_or(ApiError::FlowNotFound(id))
}
