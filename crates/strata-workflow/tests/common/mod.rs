//! Shared by the API tests: a stand-in for the core server that says who a
//! caller is.

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::PgPool;
use strata_common::{Identity, SESSION_COOKIE, bearer_token, cookie};
use strata_workflow::{AppState, app};

/// Knows `Bearer <user>` tokens and session cookies for any user name but
/// `stranger`. `admin` is an administrator.
async fn me(headers: HeaderMap) -> Result<Json<Identity>, StatusCode> {
    let header = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let user = header("authorization")
        .and_then(bearer_token)
        .or(header("cookie").and_then(|all| cookie(all, SESSION_COOKIE)))
        .filter(|user| *user != "stranger")
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Json(Identity {
        user: user.to_owned(),
        display_name: user.to_owned(),
        groups: Vec::new(),
        administrator: user == "admin",
        service: false,
    }))
}

/// The engine, connected to the stand-in.
pub async fn engine(pool: PgPool) -> Router {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let core = Router::new().route("/auth/me", get(me));
    tokio::spawn(async move { axum::serve(listener, core).await });
    app(Arc::new(AppState::new(pool, &url).unwrap()))
}
