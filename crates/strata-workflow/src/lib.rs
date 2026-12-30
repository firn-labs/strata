//! Strata workflow engine — library part.
//!
//! The middle layer of Strata: departments build flows in the visual editor
//! (frontend), the editor saves them here as JSON graph definitions, and
//! this service executes them. The binary in `main.rs` only wires this
//! router to a TCP listener, so tests drive the exact same app in-process.
//!
//! Implemented so far:
//! - Flow registration with structural validation (WORKFLOW-06 groundwork):
//!   `POST /flows`, `GET /flows`, `GET /flows/{id}`.
//! - Execution with a per-run step trace (WORKFLOW-05): every run records
//!   trigger, inputs, condition decisions, outcomes, and timestamps.
//!   `POST /flows/{id}/runs` executes and returns the trace,
//!   `GET /flows/{id}/runs?status=` lists a flow's run history,
//!   `GET /runs/{id}` returns one full trace.
//! - Export and import of all flow definitions (WORKFLOW-07) in a versioned
//!   envelope (see `docs/flow-export-format.md`): `GET /flows/export`,
//!   `GET /flows/{id}/export`, `POST /flows/import?on_conflict=`.
//!
//! Callers are identified by the core server (ACCESS-11). Every signed-in
//! user may use flows; permissions per flow come with WORKFLOW-03.
//!
//! Step nodes do not yet call the core server — that action executor lands
//! with WORKFLOW-08 behind the same trace format.

mod engine;
mod error;
mod export;
mod flow;
mod flows;
mod identity;
mod runs;

pub use engine::{RunId, RunRecord, RunStatus, StepOutcome, StepRecord};
pub use error::ApiError;
pub use export::{EXPORT_FORMAT, EXPORT_VERSION, FlowExport, ImportReport, OnConflict};
pub use flow::{FlowDefinition, FlowEdge, FlowId, FlowNode, NodeKind};

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use strata_common::{Health, HealthStatus, Identity};

pub const SERVICE: &str = "strata-workflow";

/// The database schema this service keeps its tables in.
pub const SCHEMA: &str = "strata_workflow";

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// What every request handler works with. Flows and runs are in the
/// database.
pub struct AppState {
    pool: PgPool,
    server: identity::Server,
}

impl AppState {
    /// `server_url` is where the engine reaches the core server.
    pub fn new(pool: PgPool, server_url: &str) -> Result<Self, reqwest::Error> {
        Ok(Self {
            pool,
            server: identity::Server::new(server_url)?,
        })
    }

    /// Who the engine is to the core server with this token, or `None` if
    /// the server does not accept it.
    pub async fn own_identity(&self, token: &str) -> Result<Option<Identity>, reqwest::Error> {
        self.server.identify_token(token).await
    }
}

/// Build the full API router.
pub fn app(state: std::sync::Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/flows", post(flows::create).get(flows::list))
        .route("/flows/export", get(export::export_all))
        .route("/flows/import", post(export::import))
        .route("/flows/{id}", get(flows::show))
        .route("/flows/{id}/export", get(export::export_one))
        .route(
            "/flows/{id}/runs",
            post(runs::trigger).get(runs::list_for_flow),
        )
        .route("/runs/{id}", get(runs::show))
        .with_state(state)
}

/// `GET /healthz` — `503` while the database cannot be reached.
async fn healthz(State(state): State<Arc<AppState>>) -> (StatusCode, Json<Health>) {
    let (code, status) = match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, HealthStatus::Ok),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, HealthStatus::Degraded),
    };
    let health = Health {
        service: SERVICE,
        version: env!("CARGO_PKG_VERSION"),
        status,
    };
    (code, Json(health))
}
