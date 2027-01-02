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
use std::time::Duration;

use anyhow::Context;
use strata_workflow::{AppState, MIGRATOR, SCHEMA, SERVICE, app, run_engine};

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
    let token = std::env::var("STRATA_WORKFLOW_TOKEN")
        .ok()
        .filter(|token| !token.is_empty());
    let state = Arc::new(AppState::new(pool, &server_url, token.as_deref())?);

    // Checked now, so that a wrong token shows up at the start and not in the
    // first flow.
    if token.is_some() {
        match state.own_identity().await {
            Ok(Some(identity)) => tracing::info!(user = identity.user, "known to the server"),
            Ok(None) => anyhow::bail!(
                "the core server does not accept STRATA_WORKFLOW_TOKEN; \
                 both services need the same value"
            ),
            Err(error) => tracing::warn!(%error, "the core server cannot be reached yet"),
        }
    } else {
        tracing::warn!("STRATA_WORKFLOW_TOKEN is not set; flows cannot start or do anything");
    }

    let addr = std::env::var("STRATA_WORKFLOW_ADDR").unwrap_or_else(|_| "0.0.0.0:8081".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "{SERVICE} listening");
    let engine = tokio::spawn(run_engine(state.clone(), strata_db::shutdown_requested()));
    axum::serve(listener, app(state))
        .with_graceful_shutdown(strata_db::shutdown_requested())
        .await?;
    // Steps in progress take at most this long. If they are cut off, they are
    // done again after the next start.
    let _ = tokio::time::timeout(Duration::from_secs(25), engine).await;
    Ok(())
}
