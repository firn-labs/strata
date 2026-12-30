//! Strata workflow engine.
//!
//! The middle layer of Strata: departments build flows in the visual editor
//! (frontend), the editor saves them here as JSON graph definitions, and
//! this service executes them — calling the core server's API for every
//! storage or metadata operation and logging each execution step.
//!
//! All routes and behavior live in the library (`lib.rs`); this binary
//! only binds the listener.

use std::sync::Arc;

use anyhow::Context;
use strata_workflow::{AppState, MIGRATOR, SCHEMA, SERVICE, app};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL must be set, e.g. postgres://strata:password@localhost/strata")?;
    let pool = strata_db::connect(&database_url, SCHEMA, &MIGRATOR)
        .await
        .context("cannot open the database")?;
    let server_url =
        std::env::var("STRATA_SERVER_URL").unwrap_or_else(|_| "http://localhost:8080".into());
    let state = AppState::new(pool, &server_url)?;

    // The engine's own identity, for acting on documents. Checked now, so
    // that a wrong token shows up at the start and not in the first flow.
    if let Ok(token) = std::env::var("STRATA_WORKFLOW_TOKEN")
        && !token.is_empty()
    {
        match state.own_identity(&token).await {
            Ok(Some(identity)) => tracing::info!(user = identity.user, "known to the server"),
            Ok(None) => anyhow::bail!(
                "the core server does not accept STRATA_WORKFLOW_TOKEN; \
                 both services need the same value"
            ),
            Err(error) => tracing::warn!(%error, "the core server cannot be reached yet"),
        }
    }
    let app = app(Arc::new(state));

    let addr = std::env::var("STRATA_WORKFLOW_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "{SERVICE} listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(strata_db::shutdown_requested())
        .await?;
    Ok(())
}
