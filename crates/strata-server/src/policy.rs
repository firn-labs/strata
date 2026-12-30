//! Runtime administration of the server's policies.
//!
//! ACCESS-10 demands that permissions be *assignable* per status, and the
//! API-first rule demands that assignment happen over the API — so policies
//! are server state, not configuration baked into the binary.
//!
//! Every signed-in caller may read the policies, administrators replace them.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{Actor, PlacementPolicy, RetentionPlan, StatusPolicy, Trustee};

use crate::error::ApiError;
use crate::identity::{Administrator, Principal};
use crate::{AppState, access, audit};

/// A policy kept in the `settings` table.
pub(crate) trait Setting: Serialize + DeserializeOwned + Send + Unpin + 'static {
    const KEY: &'static str;
    /// What applies until somebody replaces it.
    fn baseline() -> Self;
}

impl Setting for StatusPolicy {
    const KEY: &'static str = "status_policy";
    fn baseline() -> Self {
        StatusPolicy::baseline()
    }
}

impl Setting for PlacementPolicy {
    const KEY: &'static str = "placement_policy";
    fn baseline() -> Self {
        PlacementPolicy::baseline()
    }
}

impl Setting for RetentionPlan {
    const KEY: &'static str = "retention_plan";
    /// Empty: standard deadlines are a deployment's legal decision, not
    /// something to ship defaults for.
    fn baseline() -> Self {
        RetentionPlan::default()
    }
}

/// The setting currently in force.
pub(crate) async fn current<T: Setting>(conn: &mut PgConnection) -> Result<T, ApiError> {
    let stored: Option<Jsonb<T>> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(T::KEY)
        .fetch_optional(conn)
        .await?;
    Ok(stored.map_or_else(T::baseline, |Jsonb(value)| value))
}

pub(crate) async fn store<T: Setting + Sync>(
    conn: &mut PgConnection,
    value: &T,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(T::KEY)
    .bind(Jsonb(value))
    .execute(conn)
    .await?;
    Ok(())
}

async fn put<T: Setting + Sync>(
    state: &AppState,
    actor: &Actor,
    value: T,
    named: Vec<Trustee>,
) -> Result<Json<T>, ApiError> {
    let mut tx = state.pool.begin().await?;
    access::check_trustees(&mut tx, named.iter().collect()).await?;
    let previous: T = current(&mut tx).await?;
    store(&mut tx, &value).await?;
    let details = serde_json::json!({ "setting": T::KEY, "from": previous, "to": value });
    audit::record(&mut tx, &actor.user, "setting.replaced", None, details).await?;
    tx.commit().await?;
    tracing::info!(by = %actor.user, setting = T::KEY, "setting replaced");
    Ok(Json(value))
}

async fn get<T: Setting>(state: &AppState) -> Result<Json<T>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(current(&mut conn).await?))
}

/// `GET /policy/status` — the status policy currently in force.
pub async fn status_show(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
) -> Result<Json<StatusPolicy>, ApiError> {
    get(&state).await
}

/// `PUT /policy/status` — replace the policy; takes effect immediately.
pub async fn status_replace(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(policy): Json<StatusPolicy>,
) -> Result<Json<StatusPolicy>, ApiError> {
    let trustees = policy.rules.values().flat_map(BTreeMap::values).flatten();
    let named = trustees.cloned().collect();
    put(&state, &actor, policy, named).await
}

/// `GET /policy/placement` — the placement policy currently in force.
pub async fn placement_show(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
) -> Result<Json<PlacementPolicy>, ApiError> {
    get(&state).await
}

/// `PUT /policy/placement` — replace the policy; takes effect immediately.
///
/// Applies to placements decided from now on; existing blobs are re-placed
/// when their document is next reclassified.
pub async fn placement_replace(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(policy): Json<PlacementPolicy>,
) -> Result<Json<PlacementPolicy>, ApiError> {
    put(&state, &actor, policy, Vec::new()).await
}

/// `GET /retention/plan` — the retention plan currently in force.
pub async fn plan_show(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
) -> Result<Json<RetentionPlan>, ApiError> {
    get(&state).await
}

/// `PUT /retention/plan` — replace the plan; takes effect immediately.
pub async fn plan_replace(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(plan): Json<RetentionPlan>,
) -> Result<Json<RetentionPlan>, ApiError> {
    put(&state, &actor, plan, Vec::new()).await
}
