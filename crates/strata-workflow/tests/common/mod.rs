//! Shared by the API tests: the engine, connected to a real core server.

// Not every test file uses everything.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_workflow::{AppState, app, run_until_idle};
use tokio::sync::Notify;
use tower::ServiceExt;

#[path = "../../../strata-server/tests/common/mod.rs"]
pub mod core;

const TOKEN: &str = "a token only the two services know";

/// What can go wrong between the engine and the server.
#[derive(Default)]
pub struct Line {
    /// The server does not work at the moment.
    pub down: AtomicBool,
    /// Stop the next change to a document on its way to the server…
    pub hold: AtomicBool,
    /// …tell when it is there…
    pub held: Notify,
    /// …and let it continue.
    pub release: Notify,
}

impl Line {
    async fn pass(self: Arc<Self>, request: Request, next: Next) -> Response {
        if self.down.load(Ordering::SeqCst) {
            return StatusCode::BAD_GATEWAY.into_response();
        }
        if !request.method().is_safe() && self.hold.swap(false, Ordering::SeqCst) {
            self.held.notify_one();
            self.release.notified().await;
        }
        next.run(request).await
    }
}

pub struct Stack {
    /// The engine's database; the server has one of its own.
    pub pool: PgPool,
    pub server: core::Server,
    pub line: Arc<Line>,
    pub engine: Arc<AppState>,
    url: String,
}

/// A database of its own within that of the test.
pub async fn schema(pool: &PgPool, name: &'static str) -> PgPool {
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {name}")))
        .execute(pool)
        .await
        .unwrap();
    let options = pool.connect_options().as_ref().clone();
    PgPool::connect_with(options.options([("search_path", name)]))
        .await
        .unwrap()
}

/// Both services with the accounts `alice`, `bob`, `carol`, and `admin`, and
/// the open folders `/shared` and `/done`.
pub async fn stack(pool: PgPool) -> Stack {
    let core_pool = schema(&pool, "core").await;
    strata_server::MIGRATOR.run(&core_pool).await.unwrap();
    let server = core::serve(&core_pool, strata_server::AppState::new(core_pool.clone())).await;
    server.state.set_workflow_token(Some(TOKEN)).await.unwrap();
    core::open_folder(&core_pool, "/done").await;

    let line = Arc::new(Line::default());
    let on_the_line = line.clone();
    let router = strata_server::app(server.state.clone()).layer(from_fn(move |request, next| {
        on_the_line.clone().pass(request, next)
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });

    let engine = Arc::new(AppState::new(pool.clone(), &url, Some(TOKEN)).unwrap());
    // From here on, what happens counts.
    run_until_idle(&engine).await.unwrap();
    Stack {
        pool,
        server,
        line,
        engine,
        url,
    }
}

impl Stack {
    /// An engine that has just been started, on the same database.
    pub fn another_engine(&self) -> Arc<AppState> {
        self.engine_on(self.pool.clone())
    }

    /// An engine with a different database.
    pub fn engine_on(&self, pool: PgPool) -> Arc<AppState> {
        Arc::new(AppState::new(pool, &self.url, Some(TOKEN)).unwrap())
    }

    pub async fn run(&self) {
        run_until_idle(&self.engine).await.unwrap();
    }

    /// A request to the engine.
    pub async fn send(
        &self,
        user: &str,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        send(&app(self.engine.clone()), user, method, uri, body).await
    }

    /// [`Self::send`] for what has to work.
    pub async fn ok(&self, user: &str, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.send(user, method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status} {answer}");
        answer
    }

    /// Put an account into exactly these groups.
    pub async fn account(&self, user: &str, groups: &[&str]) {
        let pool = self.core_pool().await;
        core::account(&pool, user, groups).await;
    }

    pub async fn core_pool(&self) -> PgPool {
        let options = self.pool.connect_options().as_ref().clone();
        PgPool::connect_with(options.options([("search_path", "core")]))
            .await
            .unwrap()
    }

    /// Create a flow that is on. Returns its path.
    pub async fn flow(&self, user: &str, mut flow: Value) -> String {
        flow["enabled"] = json!(true);
        let flow = self.ok(user, "POST", "/flows", flow).await;
        format!("/flows/{}", flow["id"].as_str().unwrap())
    }

    /// Create a document on the server. Returns its id.
    pub async fn document(&self, user: &str, body: Value) -> String {
        let (status, document) = self
            .server
            .send(user, "POST", "/documents", core::filed(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{document}");
        document["id"].as_str().unwrap().to_owned()
    }

    /// A document as `user` sees it.
    pub async fn see(&self, user: &str, document: &str) -> Value {
        let uri = format!("/documents/{document}");
        let (status, document) = self.server.send(user, "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{document}");
        document
    }

    /// Start a flow through its node `start`. Returns the path of the run.
    pub async fn start(&self, user: &str, flow: &str, document: Option<&str>) -> String {
        let body = json!({ "trigger": "start", "document": document });
        let run = self.ok(user, "POST", &format!("{flow}/runs"), body).await;
        format!("/runs/{}", run["id"].as_str().unwrap())
    }

    /// The runs of a flow as `user` sees them, newest first.
    pub async fn runs(&self, user: &str, flow: &str) -> Vec<Value> {
        let uri = format!("{flow}/runs");
        let runs = self.ok(user, "GET", &uri, Value::Null).await;
        runs.as_array().unwrap().clone()
    }

    /// The newest run of a flow in full.
    pub async fn latest_run(&self, user: &str, flow: &str) -> Value {
        let runs = self.runs(user, flow).await;
        let id = runs.first().expect("a run")["id"].as_str().unwrap();
        self.ok(user, "GET", &format!("/runs/{id}"), Value::Null)
            .await
    }

    /// Let all pauses and leases run out.
    pub async fn time_passes(&self) {
        sqlx::query(
            "UPDATE runs SET next_at = next_at - interval '1 day',
                 leased_until = leased_until - interval '1 day'",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    pub async fn disable(&self, user: &str) {
        sqlx::query("UPDATE users SET disabled = TRUE WHERE name = $1")
            .bind(user)
            .execute(&self.core_pool().await)
            .await
            .unwrap();
    }
}

pub async fn send(
    router: &Router,
    user: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer token of {user}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// The nodes a run visited.
pub fn visited(run: &Value) -> Vec<&str> {
    let trace = run["trace"].as_array().unwrap();
    trace
        .iter()
        .map(|step| step["node"].as_str().unwrap())
        .collect()
}

/// A flow that does these things one after the other. The first node is the
/// trigger `start`, the others are called `1`, `2`, and so on.
pub fn sequence(trigger: Value, steps: &[Value]) -> Value {
    let mut nodes = vec![json!({ "id": "start", "kind": "trigger", "config": trigger })];
    let mut edges = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let id = (index + 1).to_string();
        let from = if index == 0 {
            "start".into()
        } else {
            index.to_string()
        };
        let asked = index > 0 && steps[index - 1].get("assignees").is_some();
        let mut edge = json!({ "from": from, "to": id });
        if asked {
            edge["branch"] = json!("approved");
        }
        edges.push(edge);
        let kind = if step.get("assignees").is_some() {
            "approval"
        } else {
            "step"
        };
        nodes.push(json!({ "id": id, "kind": kind, "config": step }));
    }
    json!({ "name": "Sequence", "nodes": nodes, "edges": edges })
}

pub fn set(key: &str, value: &str) -> Value {
    json!({ "action": "set_metadata", "values": { key: value } })
}

pub fn move_to(folder: &str) -> Value {
    json!({ "action": "move", "folder": folder })
}
