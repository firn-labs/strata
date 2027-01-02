//! Calls to other systems: who may make them, where they lead, and that
//! secrets stay secret (WORKFLOW-09).

mod common;

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::{AppState, OperatorKey, app};

const TOKEN: &str = "a token only the two services know";

/// What another system was sent: method, path, and headers.
type Seen = Arc<Mutex<Vec<(String, String, HeaderMap)>>>;

/// Another system on this machine. Returns its address.
async fn system(seen: &Seen) -> String {
    let seen = seen.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = axum::Router::new().fallback(async move |request: Request| {
        let (parts, body) = request.into_parts();
        let path = parts.uri.path().to_owned();
        let headers = parts.headers;
        let echo = headers["x-api-key"].to_str().unwrap_or_default().to_owned();
        seen.lock()
            .unwrap()
            .push((parts.method.to_string(), parts.uri.to_string(), headers));
        let answer: Response = match path.as_str() {
            "/api/elsewhere" => Redirect::temporary("http://127.0.0.1:1/stolen").into_response(),
            "/api/broken" => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            "/api/huge" => "x".repeat(2 * 1024 * 1024).into_response(),
            "/api/text" => "plain".into_response(),
            _ => {
                let body = axum::body::to_bytes(body, 9999).await.unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                Json(json!({ "you_sent": body, "your_key": echo })).into_response()
            }
        };
        answer
    });
    tokio::spawn(async move { axum::serve(listener, router).await });
    url
}

async fn server(pool: &PgPool) -> Server {
    let server = common::serve(pool, AppState::new(pool.clone())).await;
    server.state.set_workflow_token(Some(TOKEN)).await.unwrap();
    server
}

fn connection(url: &str) -> Value {
    json!({
        "url": format!("{url}/api/"), "private_network": true, "access": [{ "user": "alice" }],
        "secrets": { "X-Api-Key": "very secret" },
    })
}

/// A call as a step of a flow that `person` is responsible for.
async fn call(server: &Server, person: &str, body: Value) -> (StatusCode, Value) {
    let request = axum::http::Request::post("/calls")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("x-strata-on-behalf-of", person);
    let (status, _, answer) = server.exchange(request, body).await;
    (status, answer)
}

fn get(path: &str) -> Value {
    json!({ "connection": "erp", "method": "get", "path": path, "key": "run-1" })
}

async fn set(server: &Server, user: &str, body: Value) -> (StatusCode, Value) {
    server.send(user, "PUT", "/connections/erp", body).await
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_call_carries_the_secret_and_the_key(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    let (status, shown) = set(&server, "admin", connection(&url)).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["secrets"], json!(["x-api-key"]));

    let mut request = get("/orders?year=2027");
    request["method"] = json!("post");
    request["body"] = json!({ "total": 5 });
    let (status, answer) = call(&server, "alice", request).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["status"], 200);
    assert_eq!(answer["body"]["you_sent"], json!({ "total": 5 }));
    // Also where the other system repeats it.
    assert_eq!(answer["body"]["your_key"], "…");

    let seen = seen.lock().unwrap();
    let (method, uri, headers) = &seen[0];
    assert_eq!(
        (method.as_str(), uri.as_str()),
        ("POST", "/api/orders?year=2027")
    );
    assert_eq!(headers["x-api-key"], "very secret");
    assert_eq!(headers["idempotency-key"], "run-1");
    assert!(!headers.contains_key("authorization"));
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn secrets_are_nowhere_to_be_read(pool: PgPool) {
    let server = server(&pool).await;
    set(&server, "admin", connection("http://erp.internal")).await;
    for user in ["admin", "alice"] {
        let (_, list) = server.send(user, "GET", "/connections", Value::Null).await;
        assert_eq!(list[0]["name"], "erp", "{user}");
        assert!(!list.to_string().contains("very secret"), "{user}");
    }
    // Everybody else gets no more than they need.
    let (_, list) = server
        .send("alice", "GET", "/connections", Value::Null)
        .await;
    assert_eq!(
        list,
        json!([{ "name": "erp", "url": "http://erp.internal/api" }])
    );
    let (_, list) = server.send("bob", "GET", "/connections", Value::Null).await;
    assert_eq!(list, json!([]));

    let (_, audit) = server.send("admin", "GET", "/audit", Value::Null).await;
    assert!(audit.to_string().contains("connection.set"));
    assert!(!audit.to_string().contains("very secret"));
    let stored: String = sqlx::query_scalar("SELECT connections::text FROM connections")
        .fetch_one(&pool)
        .await
        .unwrap();
    let in_hex = "very secret"
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    assert!(!stored.contains("very secret") && !stored.contains(&in_hex));
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn secrets_do_not_follow_to_another_host(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    set(&server, "admin", connection("http://erp.internal")).await;
    // Kept while the host stays the same…
    let mut same = connection("http://erp.internal");
    same["secrets"] = json!({});
    same["url"] = json!("http://erp.internal/v2");
    let (_, shown) = set(&server, "admin", same).await;
    assert_eq!(shown["secrets"], json!(["x-api-key"]));
    // …but not sent to another one.
    let mut moved = connection(&url);
    moved["secrets"] = json!({});
    let (_, shown) = set(&server, "admin", moved).await;
    assert_eq!(shown["secrets"], json!([]));

    // Not even if the address is changed in the database.
    set(&server, "admin", connection("http://erp.internal")).await;
    sqlx::query("UPDATE connections SET url = $1")
        .bind(&url)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(&server, "alice", get("/")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(seen.lock().unwrap().is_empty());
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn only_administrators_decide_and_only_flows_call(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    let (status, _) = set(&server, "alice", connection(&url)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    set(&server, "admin", connection(&url)).await;
    let (status, _) = server
        .send("alice", "DELETE", "/connections/erp", Value::Null)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for user in ["alice", "admin"] {
        let (status, _) = server.send(user, "POST", "/calls", get("/")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{user}");
    }
    // Bob is not on the list, and being an administrator does not help.
    for person in ["bob", "admin"] {
        let (status, answer) = call(&server, person, get("/")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{person}");
        assert!(answer["error"].as_str().unwrap().contains("no connection"));
    }
    // A document nobody showed them stays unknown, too.
    let mut request = get("/");
    request["document"] = json!(uuid::Uuid::new_v4());
    assert_eq!(
        call(&server, "alice", request).await.0,
        StatusCode::NOT_FOUND
    );
    assert!(seen.lock().unwrap().is_empty());

    server
        .send("admin", "DELETE", "/connections/erp", Value::Null)
        .await;
    assert_eq!(
        call(&server, "alice", get("/")).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn internal_addresses_need_to_be_allowed(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    let mut body = connection(&url);
    body["private_network"] = json!(false);
    assert_eq!(
        set(&server, "admin", body).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut body = connection("https://localhost");
    body["private_network"] = json!(false);
    // A name can only be judged when it is used.
    assert_eq!(set(&server, "admin", body).await.0, StatusCode::OK);
    let (status, answer) = call(&server, "alice", get("/")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        answer["error"].as_str().unwrap().contains("not permitted"),
        "{answer}"
    );

    for never in [
        "http://169.254.169.254",
        "http://[fe80::1]",
        "http://0.0.0.0",
        "file:///etc",
    ] {
        let (status, _) = set(&server, "admin", connection(never)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{never}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn answers_are_limited_and_redirects_not_followed(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    set(&server, "admin", connection(&url)).await;
    let (_, answer) = call(&server, "alice", get("/elsewhere")).await;
    assert_eq!(answer, json!({ "status": 307, "body": null }));
    let (_, answer) = call(&server, "alice", get("/broken")).await;
    assert_eq!(answer["status"], 500);
    let (_, answer) = call(&server, "alice", get("/text")).await;
    assert_eq!(answer, json!({ "status": 200, "body": null }));
    let (status, _) = call(&server, "alice", get("/huge")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let before = seen.lock().unwrap().len();
    let (status, _) = call(&server, "alice", get("/../secret")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(seen.lock().unwrap().len(), before);

    // Nobody listens there: this may pass.
    set(&server, "admin", connection("http://127.0.0.1:1")).await;
    assert_eq!(
        call(&server, "alice", get("/")).await.0,
        StatusCode::BAD_GATEWAY
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn what_cannot_be_a_secret_header_is_refused(pool: PgPool) {
    let server = server(&pool).await;
    for (name, value) in [
        ("Host", "x"),
        ("a b", "x"),
        ("x-key", "a\r\nb: c"),
        ("x-key", ""),
    ] {
        let mut body = connection("http://erp.internal");
        body["secrets"] = json!({ name: value });
        let (status, answer) = set(&server, "admin", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{name}");
        assert!(!answer.to_string().contains("b: c"));
    }
    let mut body = connection("http://erp.internal");
    body["access"] = json!([{ "group": "nobody" }]);
    assert_eq!(
        set(&server, "admin", body).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // A group that may use a connection cannot disappear unnoticed.
    let mut body = connection("http://erp.internal");
    body["access"] = json!([{ "group": "accounting" }]);
    assert_eq!(set(&server, "admin", body).await.0, StatusCode::OK);
    let (status, _) = server
        .send("admin", "DELETE", "/groups/accounting", Value::Null)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn secrets_need_the_operators_key(pool: PgPool) {
    let server = server(&pool).await;
    let seen = Seen::default();
    let url = system(&seen).await;
    set(&server, "admin", connection(&url)).await;
    let other = AppState::with_storage(pool.clone(), Vec::new(), OperatorKey::generate());
    let request = axum::http::Request::post("/calls")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("x-strata-on-behalf-of", "alice")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(get("/").to_string()))
        .unwrap();
    let answer = tower::ServiceExt::oneshot(app(Arc::new(other)), request)
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(seen.lock().unwrap().is_empty());
}
