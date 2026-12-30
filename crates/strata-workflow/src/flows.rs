//! Flow registration API.
//!
//! The visual editor saves its JSON graph here; the engine executes exactly
//! what is stored (WORKFLOW-06). Definitions are validated structurally at
//! registration so runs never meet dangling edges. A definition is
//! stored as the one JSON document it is.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use sqlx::types::Json as Jsonb;
use sqlx::{PgExecutor, PgPool};

use crate::AppState;
use crate::error::ApiError;
use crate::flow::{FlowDefinition, FlowEdge, FlowId, FlowNode};
use crate::identity::Principal;

/// One stored definition.
pub(crate) async fn find(pool: &PgPool, id: FlowId) -> Result<FlowDefinition, ApiError> {
    sqlx::query_scalar("SELECT definition FROM flows WHERE id = $1")
        .bind(id.0)
        .fetch_optional(pool)
        .await?
        .map(|Jsonb(flow)| flow)
        .ok_or(ApiError::FlowNotFound(id))
}

/// Every stored definition, by name, then id — a stable order.
pub(crate) async fn all(pool: &PgPool) -> Result<Vec<FlowDefinition>, ApiError> {
    let stored: Vec<Jsonb<FlowDefinition>> = sqlx::query_scalar("SELECT definition FROM flows")
        .fetch_all(pool)
        .await?;
    let mut flows: Vec<_> = stored.into_iter().map(|Jsonb(flow)| flow).collect();
    // Sorted here, not in SQL: the result must not depend on the collation
    // the database happens to use.
    flows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.0.cmp(&b.id.0)));
    Ok(flows)
}

/// Store a definition, replacing one with the same id.
pub(crate) async fn store(
    executor: impl PgExecutor<'_>,
    flow: &FlowDefinition,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO flows (id, definition) VALUES ($1, $2)
         ON CONFLICT (id) DO UPDATE SET definition = EXCLUDED.definition",
    )
    .bind(flow.id.0)
    .bind(Jsonb(flow))
    .execute(executor)
    .await?;
    Ok(())
}

/// A definition as submitted by the editor: the engine assigns the id.
#[derive(Debug, Deserialize)]
pub struct NewFlow {
    pub name: String,
    /// Department or team that owns the flow; defaults to the caller.
    #[serde(default)]
    pub owner: Option<String>,
    pub nodes: Vec<FlowNode>,
    #[serde(default)]
    pub edges: Vec<FlowEdge>,
}

/// `POST /flows` — register a flow definition.
pub async fn create(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Json(new): Json<NewFlow>,
) -> Result<(StatusCode, Json<FlowDefinition>), ApiError> {
    let flow = FlowDefinition {
        id: FlowId::new(),
        name: new.name,
        owner: new.owner.unwrap_or(actor.user),
        nodes: new.nodes,
        edges: new.edges,
    };
    flow.validate().map_err(ApiError::InvalidFlow)?;

    store(&state.pool, &flow).await?;
    Ok((StatusCode::CREATED, Json(flow)))
}

/// `GET /flows` — all registered definitions.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
) -> Result<Json<Vec<FlowDefinition>>, ApiError> {
    Ok(Json(all(&state.pool).await?))
}

/// `GET /flows/{id}` — one definition.
pub async fn show(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
    Path(id): Path<FlowId>,
) -> Result<Json<FlowDefinition>, ApiError> {
    Ok(Json(find(&state.pool, id).await?))
}
