//! Shared by the API tests: a server whose callers exist as real accounts.

// Not every test file uses everything.
#![allow(dead_code)]

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::request::Builder;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use strata_server::{AppState, app};
use tower::ServiceExt;
use uuid::Uuid;

/// Who a test request comes from. [`Server::oneshot`] replaces these with
/// the token of an account of that name and exactly those groups; the server
/// itself never sees them. `admin` is an administrator.
pub const USER: &str = "x-test-user";
pub const GROUPS: &str = "x-test-groups";

/// The folder of all test documents that do not name one; open to everyone.
pub const SHARED: &str = "/shared";

#[derive(Clone)]
pub struct Server {
    router: Router,
    pool: PgPool,
    pub state: Arc<AppState>,
}

/// Run `state` as a fresh installation: no accounts, no folders.
pub fn serve_fresh(pool: &PgPool, state: AppState) -> Server {
    let state = Arc::new(state);
    Server {
        router: app(state.clone()),
        pool: pool.clone(),
        state,
    }
}

/// Run `state` with the accounts the tests mention and an open folder.
pub async fn serve(pool: &PgPool, state: AppState) -> Server {
    for user in ["admin", "alice", "bob", "carol"] {
        account(pool, user, &[]).await;
    }
    for group in ["accounting", "aurora", "records"] {
        create_group(pool, group).await;
    }
    for name in ["contract", "invoice", "log", "note"] {
        sqlx::query("INSERT INTO document_types VALUES ($1, '[]', now()) ON CONFLICT DO NOTHING")
            .bind(name)
            .execute(pool)
            .await
            .unwrap();
    }
    open_folder(pool, SHARED).await;
    serve_fresh(pool, state)
}

/// `body` for a new document, filed in [`SHARED`] unless it says otherwise.
pub fn filed(mut body: Value) -> Value {
    if body.get("folder").is_none() {
        body["folder"] = json!(SHARED);
    }
    body
}

/// A folder in which everyone may edit, including the folders above it.
pub async fn open_folder(pool: &PgPool, path: &str) {
    let mut parent: Option<String> = None;
    for name in path.split('/').skip(1) {
        let path = format!("{}/{name}", parent.as_deref().unwrap_or(""));
        sqlx::query(
            "INSERT INTO folders (id, path, parent, access, created_by, created_at)
             VALUES ($1, $2, $3, $4, 'admin', now()) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(&path)
        .bind(&parent)
        .bind(json!({ "edit": ["anyone"] }))
        .execute(pool)
        .await
        .unwrap();
        parent = Some(path);
    }
}

async fn create_group(pool: &PgPool, name: &str) {
    sqlx::query("INSERT INTO groups (name, created_at) VALUES ($1, now()) ON CONFLICT DO NOTHING")
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
}

/// Make sure `user` exists, is in exactly `groups`, and has a token.
pub async fn account(pool: &PgPool, user: &str, groups: &[&str]) -> String {
    let token = format!("token of {user}");
    sqlx::query(
        "INSERT INTO users (name, display_name, administrator, created_at)
         VALUES ($1, $1, $1 = 'admin', now()) ON CONFLICT DO NOTHING",
    )
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO tokens (id, hash, user_name, kind, label, created_at, last_used_at)
         VALUES ($1, $2, $3, 'api', 'test', now(), now()) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(Sha256::digest(token.as_bytes()).to_vec())
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM group_members WHERE user_name = $1")
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    for group in groups {
        create_group(pool, group).await;
        sqlx::query("INSERT INTO group_members VALUES ($1, $2, FALSE)")
            .bind(group)
            .bind(user)
            .execute(pool)
            .await
            .unwrap();
    }
    token
}

impl Server {
    /// A JSON request as `user`, answered with status and parsed body.
    pub async fn send(
        &self,
        user: &str,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(USER, user);
        let answer = self.exchange(request, body).await;
        (answer.0, answer.2)
    }

    /// Any request with a JSON body, answered with headers as well.
    pub async fn exchange(&self, request: Builder, body: Value) -> (StatusCode, HeaderMap, Value) {
        let request = request
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (parts, body) = self.clone().oneshot(request).await.unwrap().into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or_default();
        (parts.status, parts.headers, value)
    }

    pub async fn oneshot(
        self,
        mut request: Request<Body>,
    ) -> Result<Response, std::convert::Infallible> {
        let headers = request.headers_mut();
        let text = |value: HeaderValue| value.to_str().unwrap().to_owned();
        let user = headers.remove(USER).map(text);
        let groups = headers.remove(GROUPS).map(text).unwrap_or_default();
        if let Some(user) = user {
            let groups: Vec<&str> = groups
                .split(',')
                .map(str::trim)
                .filter(|group| !group.is_empty())
                .collect();
            let token = account(&self.pool, &user, &groups).await;
            let value = format!("Bearer {token}").parse().unwrap();
            headers.insert("authorization", value);
        }
        self.router.oneshot(request).await
    }
}
