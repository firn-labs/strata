//! Steps that reach beyond documents: notifications and calls to other
//! systems (WORKFLOW-04, WORKFLOW-09).

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use common::{Stack, move_to, sequence, set, stack, visited};
use serde_json::{Value, json};
use sqlx::PgPool;

/// Another system: what it will answer, and what it was sent.
#[derive(Clone, Default)]
struct System {
    answers: Arc<Mutex<VecDeque<(StatusCode, Value)>>>,
    /// Path, idempotency key, and body.
    seen: Arc<Mutex<Vec<(String, String, Value)>>>,
}

impl System {
    fn will_say(&self, status: u16, body: Value) {
        let status = StatusCode::from_u16(status).unwrap();
        self.answers.lock().unwrap().push_back((status, body));
    }

    fn seen(&self) -> Vec<(String, String, Value)> {
        self.seen.lock().unwrap().clone()
    }

    /// Connect it under the name `erp`, for flows of Alice.
    async fn connect(&self, stack: &Stack) {
        let system = self.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let router = axum::Router::new().fallback(async move |request: Request| {
            let uri = request.uri().to_string();
            let key = request.headers()["idempotency-key"]
                .to_str()
                .unwrap()
                .to_owned();
            let body = axum::body::to_bytes(request.into_body(), 9999)
                .await
                .unwrap();
            let body = serde_json::from_slice(&body).unwrap_or_default();
            system.seen.lock().unwrap().push((uri, key, body));
            let (status, body) = system.answers.lock().unwrap().pop_front().unwrap();
            (status, Json(body)).into_response()
        });
        tokio::spawn(async move { axum::serve(listener, router).await });
        let body = json!({
            "url": url, "private_network": true, "access": [{ "user": "alice" }],
            "secrets": { "authorization": "Bearer hidden" },
        });
        let (status, answer) = stack
            .server
            .send("admin", "PUT", "/connections/erp", body)
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
}

fn call(path: &str, save: Value) -> Value {
    json!({ "action": "call", "connection": "erp", "method": "get", "path": path, "save": save })
}

fn manual(steps: &[Value]) -> Value {
    sequence(json!({ "source": "manual" }), steps)
}

async fn inbox(stack: &Stack, user: &str) -> Vec<Value> {
    let (_, answer) = stack
        .server
        .send(user, "GET", "/notifications", Value::Null)
        .await;
    answer["notifications"].as_array().unwrap().clone()
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn answers_can_be_used_in_later_steps(pool: PgPool) {
    let stack = stack(pool).await;
    let system = System::default();
    system.connect(&stack).await;
    let flow = json!({
        "name": "Ask the other system",
        "nodes": [
            { "id": "start", "kind": "trigger" },
            { "id": "ask", "kind": "step", "config": {
                "action": "call", "connection": "erp", "method": "post",
                "path": "/suppliers/{{meta.supplier}}",
                "body": { "title": "{{title}}", "id": "{{document}}" },
                "save": { "limit": "terms.0.limit", "missing": "no.such.thing" } } },
            { "id": "large?", "kind": "condition",
              "config": { "input": "limit", "operator": "greater_than", "value": 1000 } },
            { "id": "note", "kind": "step", "config": set("limit", "{{input.limit}} EUR") }
        ],
        "edges": [
            { "from": "start", "to": "ask" }, { "from": "ask", "to": "large?" },
            { "from": "large?", "to": "note", "branch": "true" }
        ]
    });
    let flow = stack.flow("alice", flow).await;
    let body = json!({ "title": "bill", "metadata": { "supplier": "a/b" } });
    let id = stack.document("alice", body).await;
    system.will_say(
        200,
        json!({ "terms": [{ "limit": 1500.5 }], "private": "remark" }),
    );
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;

    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(visited(&run), ["start", "ask", "large?", "note"], "{run}");
    assert_eq!(run["input"], json!({ "limit": 1500.5 }));
    assert_eq!(
        stack.see("alice", &id).await["metadata"]["limit"],
        "1500.5 EUR"
    );
    let (path, _, sent) = &system.seen()[0];
    assert_eq!(path, "/suppliers/a%2Fb");
    assert_eq!(*sent, json!({ "title": "bill", "id": id }));
    // The log says what was kept, but not everything that was answered, and
    // never what the connection identifies itself with.
    let detail = run["trace"][1]["outcome"]["detail"].as_str().unwrap();
    assert!(detail.contains("answered 200; kept: limit"), "{detail}");
    assert!(!run.to_string().contains("remark") && !run.to_string().contains("hidden"));
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_repeated_call_is_recognizable(pool: PgPool) {
    let stack = stack(pool).await;
    let system = System::default();
    system.connect(&stack).await;
    let steps = [call("/a", json!({})), call("/b", json!({}))];
    let flow = stack.flow("alice", manual(&steps)).await;
    stack.start("alice", &flow, None).await;
    system.will_say(503, Value::Null);
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "running");
    assert!(run["last_error"].as_str().unwrap().contains("503"), "{run}");
    system.will_say(200, Value::Null);
    system.will_say(204, Value::Null);
    stack.time_passes().await;
    stack.run().await;
    assert_eq!(
        stack.latest_run("alice", &flow).await["status"],
        "completed"
    );
    let keys: Vec<_> = system.seen().into_iter().map(|(_, key, _)| key).collect();
    assert_eq!(keys.len(), 3);
    assert_eq!(keys[0], keys[1]);
    assert_ne!(keys[1], keys[2]);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_refusal_ends_the_run(pool: PgPool) {
    let stack = stack(pool).await;
    let system = System::default();
    system.connect(&stack).await;
    for (status, body, save, reason) in [
        (404, Value::Null, json!({}), "answered 404"),
        (302, Value::Null, json!({}), "redirect"),
        (
            200,
            json!({ "a": [1] }),
            json!({ "a": "a" }),
            "not a single value",
        ),
    ] {
        let flow = stack.flow("alice", manual(&[call("/x", save)])).await;
        system.will_say(status, body);
        stack.start("alice", &flow, None).await;
        stack.run().await;
        let run = stack.latest_run("alice", &flow).await;
        assert_eq!(run["status"], "failed");
        let error = run["trace"][1]["outcome"]["error"].as_str().unwrap();
        assert!(error.contains(reason), "{error}");
    }
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_flow_needs_a_connection_its_author_may_use(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = manual(&[call("/a", json!({}))]);
    let (status, _) = stack.send("alice", "POST", "/flows", flow.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    System::default().connect(&stack).await;
    stack.flow("alice", flow.clone()).await;
    let (status, answer) = stack.send("bob", "POST", "/flows", flow).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        answer["error"].as_str().unwrap().contains("erp"),
        "{answer}"
    );

    for wrong in [
        call("no-slash", json!({})),
        call("/{{nothing}}", json!({})),
        call("/a", json!({ "a.b": "c" })),
        call("/a", json!({ "a": "b..c" })),
        json!({ "action": "call", "connection": "erp", "method": "get", "body": {} }),
        json!({ "action": "call", "connection": "erp", "method": "get", "headers": {} }),
        json!({ "action": "notify", "to": [], "text": "x" }),
        json!({ "action": "notify", "to": ["anyone"], "text": "x" }),
        json!({ "action": "notify", "to": [{ "user": "bob" }], "text": " " }),
    ] {
        let (status, _) = stack
            .send(
                "alice",
                "POST",
                "/flows",
                manual(std::slice::from_ref(&wrong)),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{wrong}");
    }
    let nobody = json!({ "action": "notify", "to": [{ "user": "nobody" }], "text": "x" });
    let (status, _) = stack
        .send("alice", "POST", "/flows", manual(&[nobody]))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_step_can_tell_people_something(pool: PgPool) {
    let stack = stack(pool).await;
    let tell = json!({ "action": "notify", "to": [{ "user": "bob" }], "text": "Look at this" });
    let flow = stack.flow("alice", manual(&[tell, move_to("/done")])).await;
    let id = stack.document("alice", json!({ "title": "plan" })).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;
    assert_eq!(
        stack.latest_run("alice", &flow).await["status"],
        "completed"
    );
    let inbox = inbox(&stack, "bob").await;
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0]["subject"], "Sequence");
    assert_eq!(inbox[0]["text"], "Look at this");
    // Alice's draft stays hers.
    assert_eq!(inbox[0]["document"], Value::Null);
}

fn approval() -> Value {
    manual(&[json!({
        "assignees": [{ "user": "bob" }, { "user": "carol" }], "instructions": "Is this right?",
        "due_days": 3, "escalate_to": [{ "user": "carol" }, { "user": "dave" }],
    })])
}

fn kinds(inbox: &[Value]) -> Vec<&str> {
    inbox
        .iter()
        .map(|news| news["kind"].as_str().unwrap())
        .collect()
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn people_hear_of_new_and_overdue_tasks_once(pool: PgPool) {
    let stack = stack(pool).await;
    stack.account("dave", &[]).await;
    let flow = stack.flow("alice", approval()).await;
    stack.start("alice", &flow, None).await;
    stack.run().await;
    stack.run().await;
    let bob = inbox(&stack, "bob").await;
    assert_eq!(kinds(&bob), ["task"]);
    assert_eq!(bob[0]["text"], "Is this right?");
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(bob[0]["task"], tasks[0]["id"]);
    assert!(inbox(&stack, "dave").await.is_empty());

    sqlx::query("UPDATE tasks SET due_at = now(), notify_at = now()")
        .execute(&stack.pool)
        .await
        .unwrap();
    stack.run().await;
    // As if the engine had died before it could remember.
    sqlx::query("UPDATE tasks SET notify_at = now()")
        .execute(&stack.pool)
        .await
        .unwrap();
    stack.run().await;
    assert_eq!(kinds(&inbox(&stack, "bob").await), ["task_overdue", "task"]);
    assert_eq!(
        kinds(&inbox(&stack, "carol").await),
        ["task_overdue", "task"]
    );
    assert_eq!(kinds(&inbox(&stack, "dave").await), ["task_escalated"]);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn trouble_with_telling_does_not_hold_up_a_run(pool: PgPool) {
    use std::sync::atomic::Ordering;
    let stack = stack(pool).await;
    stack.account("dave", &[]).await;
    let flow = stack.flow("alice", approval()).await;
    stack.start("alice", &flow, None).await;
    stack.line.down.store(true, Ordering::SeqCst);
    while strata_workflow::work(&stack.engine).await.unwrap() {}
    assert!(!strata_workflow::notify(&stack.engine).await.unwrap());
    stack.line.down.store(false, Ordering::SeqCst);
    assert_eq!(stack.latest_run("alice", &flow).await["status"], "waiting");
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks.as_array().unwrap().len(), 1);
    assert!(inbox(&stack, "bob").await.is_empty());
    sqlx::query("UPDATE tasks SET notify_at = now()")
        .execute(&stack.pool)
        .await
        .unwrap();
    stack.run().await;
    assert_eq!(inbox(&stack, "bob").await.len(), 1);
}
