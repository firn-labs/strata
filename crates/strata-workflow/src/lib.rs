//! Strata workflow engine — library part.
//!
//! The middle layer of Strata: departments build flows in the visual editor
//! (frontend), the editor saves them here as JSON graph definitions, and
//! this service executes them. The binary in `main.rs` only wires this
//! router to a TCP listener, so tests drive the exact same app in-process.
//!
//! - [`flows`]: creating and changing flows, with versions, and who may run
//!   and edit them (WORKFLOW-01, WORKFLOW-03).
//! - [`triggers`]: what starts runs (WORKFLOW-04).
//! - [`engine`]: performing runs, step by step, in a way that survives a
//!   restart at any point (WORKFLOW-04, WORKFLOW-08).
//! - [`tasks`]: what people are asked to decide.
//! - [`runs`]: starting runs by hand, and the log of every run (WORKFLOW-05).
//! - [`export`]: getting all flows out and back in (WORKFLOW-07), see
//!   `docs/flow-export-format.md`.
//!
//! The API is described in `docs/workflow-api.md`. Callers are identified by
//! the core server (ACCESS-11), which also does everything that concerns
//! documents, with the rights of the person responsible for a flow.

mod condition;
mod config;
mod engine;
mod error;
mod export;
mod flow;
mod flows;
mod identity;
mod runs;
mod server;
mod tasks;
mod template;
mod triggers;

pub use engine::{RunId, RunStatus, StepOutcome, run_engine, run_until_idle, work};
pub use error::ApiError;
pub use export::{EXPORT_FORMAT, EXPORT_VERSION, FlowExport, ImportReport, OnConflict};
pub use flow::{FlowDefinition, FlowEdge, FlowId, FlowNode, NodeKind};
pub use tasks::notify;
pub use triggers::read_events;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post, put},
};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use strata_common::{Health, HealthStatus, Identity};
use tokio::sync::Notify;

pub const SERVICE: &str = "strata-workflow";

/// The database schema this service keeps its tables in.
pub const SCHEMA: &str = "strata_workflow";

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// What every request handler works with. Flows and runs are in the
/// database.
pub struct AppState {
    pool: PgPool,
    server: server::Server,
    /// Rings when there is something to do.
    wake: Notify,
}

impl AppState {
    /// `server_url` is where the engine reaches the core server, `token` what
    /// it identifies itself with. Without one, flows cannot act.
    pub fn new(
        pool: PgPool,
        server_url: &str,
        token: Option<&str>,
    ) -> Result<Self, reqwest::Error> {
        Ok(Self {
            pool,
            server: server::Server::new(server_url, token)?,
            wake: Notify::new(),
        })
    }

    /// Who the engine is to the core server, or `None` if the server does
    /// not accept its token.
    pub async fn own_identity(&self) -> Result<Option<Identity>, reqwest::Error> {
        self.server.own_identity().await
    }
}

/// Build the full API router.
pub fn app(state: std::sync::Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/flows", post(flows::create).get(flows::list))
        .route("/flows/export", get(export::export_all))
        .route("/flows/import", post(export::import))
        .route(
            "/flows/{id}",
            get(flows::show).put(flows::update).delete(flows::delete),
        )
        .route("/flows/{id}/access", put(flows::set_access))
        .route("/flows/{id}/enabled", put(flows::set_enabled))
        .route("/flows/{id}/responsible", put(flows::take_over))
        .route("/flows/{id}/versions", get(flows::versions))
        .route("/flows/{id}/versions/{version}", get(flows::show_version))
        .route("/flows/{id}/export", get(export::export_one))
        .route(
            "/flows/{id}/runs",
            post(runs::start).get(runs::list_for_flow),
        )
        .route("/runs/{id}", get(runs::show))
        .route("/runs/{id}/cancel", post(runs::cancel))
        .route("/tasks", get(tasks::mine))
        .route("/tasks/{id}", get(tasks::show))
        .route("/tasks/{id}/decision", post(tasks::decide))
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
