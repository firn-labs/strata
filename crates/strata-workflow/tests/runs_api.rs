//! Runs: what they do, that they survive, and what their log tells
//! (WORKFLOW-04, WORKFLOW-05, WORKFLOW-08).

mod common;

use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use common::{move_to, sequence, set, stack, visited};
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_workflow::{run_until_idle, work};

/// Small bills are filed at once, others get a mark.
fn bills() -> Value {
    json!({
        "name": "Bills",
        "nodes": [
            { "id": "start", "kind": "trigger" },
            { "id": "big?", "kind": "condition",
              "config": { "field": "meta.amount", "operator": "greater_than", "value": 1000 } },
            { "id": "mark", "kind": "step", "config": set("check", "yes") },
            { "id": "file", "kind": "step", "config": move_to("/done") },
            { "id": "use", "kind": "step",
              "config": { "action": "change_status", "to": "in_use", "comment": "filed" } }
        ],
        "edges": [
            { "from": "start", "to": "big?" },
            { "from": "big?", "to": "mark", "branch": "true" },
            { "from": "big?", "to": "file", "branch": "false" },
            { "from": "file", "to": "use" }
        ]
    })
}

fn bill(amount: &str) -> Value {
    json!({ "title": "bill", "metadata": { "amount": amount } })
}

/// How often the document was changed.
async fn changes(stack: &common::Stack, document: &str) -> usize {
    let uri = format!("/documents/{document}/audit");
    let (_, entries) = stack.server.send("alice", "GET", &uri, Value::Null).await;
    let entries = entries.as_array().unwrap();
    entries
        .iter()
        .filter(|entry| entry["action"] == "document.updated")
        .count()
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_run_changes_the_document_and_says_how(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack.flow("alice", bills()).await;
    let small = stack.document("alice", bill("999.99")).await;
    let big = stack.document("alice", bill("1000.01")).await;

    stack.start("alice", &flow, Some(&small)).await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "completed", "{run}");
    assert_eq!(visited(&run), ["start", "big?", "file", "use"]);
    assert_eq!(run["steps"], 4);
    assert_eq!(run["document"], small);
    assert_eq!(run["triggered_by"], "alice");
    let trace = &run["trace"];
    assert_eq!(trace[1]["outcome"]["branch"], "false");
    let reason = trace[1]["outcome"]["reason"].as_str().unwrap();
    assert!(reason.contains("999.99"), "{reason}");
    assert_eq!(trace[1]["outcome"]["actual"], "999.99");
    assert_eq!(trace[2]["outcome"]["detail"], "moved to /done");
    let document = stack.see("alice", &small).await;
    assert_eq!(document["folder"], "/done");
    assert_eq!(document["status"], "in_use");

    stack.start("alice", &flow, Some(&big)).await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(visited(&run), ["start", "big?", "mark"]);
    let document = stack.see("alice", &big).await;
    assert_eq!(document["metadata"]["check"], "yes");
    assert_eq!(document["metadata"]["amount"], "1000.01");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn refusals_end_the_run_with_a_readable_reason(pool: PgPool) {
    let stack = stack(pool).await;
    sqlx::query(
        r#"INSERT INTO document_types VALUES ('bill',
            '[{"key": "due", "label": "Due", "kind": "date", "required": true}]', now())"#,
    )
    .execute(&stack.core_pool().await)
    .await
    .unwrap();
    let steps = [set("due", "soon"), set("never", "reached")];
    let flow = stack.flow("alice", sequence(json!({}), &steps)).await;
    let body = json!({ "title": "b", "doc_type": "bill", "metadata": { "due": "2027-01-31" } });
    let id = stack.document("alice", body).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;

    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "failed");
    assert_eq!(visited(&run), ["start", "1"]);
    let error = run["trace"][1]["outcome"]["error"].as_str().unwrap();
    assert!(error.contains("due is"), "{error}");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_missing_value_is_not_a_small_one(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack.flow("alice", bills()).await;
    let id = stack.document("alice", json!({ "title": "bill" })).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "failed");
    assert_eq!(stack.see("alice", &id).await["folder"], "/shared");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn an_outage_delays_a_run_but_does_not_end_it(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &flow, Some(&id)).await;

    work(&stack.engine).await.unwrap();
    stack.line.down.store(true, Ordering::SeqCst);
    assert!(work(&stack.engine).await.unwrap());
    // Not again right away.
    assert!(!work(&stack.engine).await.unwrap());
    stack.line.down.store(false, Ordering::SeqCst);
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "running");
    assert_eq!(run["attempts"], 1);
    assert!(run["last_error"].as_str().unwrap().contains("502"));
    assert!(run["next_at"].is_string());

    stack.time_passes().await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "completed");
    assert_eq!(run["attempts"], 0);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn an_outage_that_does_not_end_ends_the_run(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &flow, Some(&id)).await;
    work(&stack.engine).await.unwrap();
    stack.line.down.store(true, Ordering::SeqCst);
    let mut attempts = 0;
    while work(&stack.engine).await.unwrap() {
        attempts += 1;
        stack.time_passes().await;
    }
    stack.line.down.store(false, Ordering::SeqCst);
    assert_eq!(attempts, 12);
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "failed");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn two_engines_never_do_the_same_step(pool: PgPool) {
    let stack = stack(pool).await;
    let steps = [set("a", "1"), set("a", "2"), set("a", "3")];
    let flow = stack.flow("alice", sequence(json!({}), &steps)).await;
    let mut documents = Vec::new();
    for _ in 0..8 {
        let id = stack.document("alice", json!({ "title": "x" })).await;
        stack.start("alice", &flow, Some(&id)).await;
        documents.push(id);
    }
    let engines: Vec<_> = (0..4)
        .map(|_| stack.another_engine())
        .map(|engine| tokio::spawn(async move { run_until_idle(&engine).await.unwrap() }))
        .collect();
    for engine in engines {
        engine.await.unwrap();
    }
    stack.run().await;
    for run in stack.runs("alice", &flow).await {
        assert_eq!(run["status"], "completed");
        assert_eq!(run["steps"], 4);
    }
    for document in &documents {
        assert_eq!(changes(&stack, document).await, 3);
    }
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_killed_engine_is_replaced_by_the_next_one(pool: PgPool) {
    let stack = stack(pool).await;
    let steps = [set("a", "1"), move_to("/done")];
    let flow = stack.flow("alice", sequence(json!({}), &steps)).await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &flow, Some(&id)).await;

    // It dies in the middle of the first step.
    stack.line.hold.store(true, Ordering::SeqCst);
    let engine = stack.another_engine();
    let killed = tokio::spawn(async move { run_until_idle(&engine).await });
    stack.line.held.notified().await;
    killed.abort();
    assert!(killed.await.unwrap_err().is_cancelled());

    // Nobody else touches the run while it might still be at work.
    stack.run().await;
    assert_eq!(stack.latest_run("alice", &flow).await["steps"], 1);
    stack.time_passes().await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "completed", "{run}");
    assert_eq!(visited(&run), ["start", "1", "2"]);
    assert_eq!(stack.see("alice", &id).await["folder"], "/done");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn an_engine_that_was_too_slow_does_not_disturb(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &flow, Some(&id)).await;

    stack.line.hold.store(true, Ordering::SeqCst);
    let engine = stack.another_engine();
    let slow = tokio::spawn(async move { run_until_idle(&engine).await.unwrap() });
    stack.line.held.notified().await;
    stack.time_passes().await;
    stack.run().await;
    assert_eq!(
        stack.latest_run("alice", &flow).await["status"],
        "completed"
    );

    stack.line.release.notify_one();
    slow.await.unwrap();
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(visited(&run), ["start", "1"]);
    assert_eq!(run["steps"], 2);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_run_finishes_with_the_version_it_started_with(pool: PgPool) {
    let stack = stack(pool).await;
    let uri = stack
        .flow("alice", sequence(json!({}), &[set("a", "old")]))
        .await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &uri, Some(&id)).await;
    let mut flow = stack.ok("alice", "GET", &uri, Value::Null).await;
    flow["nodes"][1]["config"] = set("a", "new");
    stack.ok("alice", "PUT", &uri, flow).await;
    stack.run().await;
    assert_eq!(stack.see("alice", &id).await["metadata"]["a"], "old");
    assert_eq!(stack.latest_run("alice", &uri).await["version"], 1);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn lost_rights_count_from_the_next_step(pool: PgPool) {
    let stack = stack(pool).await;
    let ask = json!({ "assignees": [{ "user": "carol" }] });
    let steps = [ask, set("a", "1")];
    let flow = stack.flow("alice", sequence(json!({}), &steps)).await;
    // Bob's document, which Alice may edit until the folder is closed.
    let id = stack.document("bob", json!({ "title": "x" })).await;
    let status = format!("/documents/{id}/status");
    let to = json!({ "to": "in_use" });
    stack.server.send("bob", "POST", &status, to).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;

    sqlx::query(r#"UPDATE folders SET access = '{"edit": [{"user": "bob"}]}'"#)
        .execute(&stack.core_pool().await)
        .await
        .unwrap();
    let tasks = stack.ok("carol", "GET", "/tasks", Value::Null).await;
    let task = format!("/tasks/{}/decision", tasks[0]["id"].as_str().unwrap());
    let yes = json!({ "decision": "approved" });
    stack.ok("carol", "POST", &task, yes).await;
    stack.run().await;

    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "failed");
    assert_eq!(stack.see("bob", &id).await["metadata"], json!({}));
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn nobody_acts_with_the_rights_of_a_disabled_person(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let id = stack.document("alice", json!({ "title": "x" })).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.disable("alice").await;
    stack.run().await;

    let run = stack.latest_run("admin", &flow).await;
    assert_eq!(run["status"], "failed");
    let outcome: Value = sqlx::query_scalar("SELECT outcome FROM run_steps WHERE seq = 1")
        .fetch_one(&stack.pool)
        .await
        .unwrap();
    let error = outcome["error"].as_str().unwrap();
    assert!(
        error.contains("alice") && error.contains("responsible"),
        "{error}"
    );
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn the_log_keeps_what_the_reader_may_not_know(pool: PgPool) {
    let stack = stack(pool).await;
    let mut bills = bills();
    bills["access"] = json!({ "run": [{ "user": "bob" }], "edit": [{ "user": "alice" }] });
    let flow = stack.flow("alice", bills).await;
    // Still a draft after the run, and thereby only Alice's business.
    let id = stack.document("alice", bill("5000")).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;

    let run = stack.latest_run("bob", &flow).await;
    assert_eq!(run["withheld"], true);
    assert_eq!(run["document"], Value::Null);
    assert_eq!(visited(&run), ["start", "big?", "mark"]);
    assert!(!run.to_string().contains("5000"), "{run}");

    // Nor can Bob point the flow at it.
    let body = json!({ "trigger": "start", "document": id });
    let (status, _) = stack
        .send("bob", "POST", &format!("{flow}/runs"), body)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn only_what_is_meant_for_it_starts_by_hand(pool: PgPool) {
    let stack = stack(pool).await;
    let filed = sequence(json!({ "source": "filed" }), &[set("a", "1")]);
    let filed = stack.flow("alice", filed).await;
    let manual = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    for (flow, trigger, hint) in [
        (&filed, "start", "by itself"),
        (&manual, "1", "only trigger nodes"),
        (&manual, "ghost", "no node"),
    ] {
        let uri = format!("{flow}/runs");
        let (status, answer) = stack
            .send("alice", "POST", &uri, json!({ "trigger": trigger }))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(answer["error"].as_str().unwrap().contains(hint), "{answer}");
    }

    let off = format!("{manual}/enabled");
    stack.ok("alice", "PUT", &off, json!(false)).await;
    let uri = format!("{manual}/runs");
    let (status, _) = stack
        .send("alice", "POST", &uri, json!({ "trigger": "start" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn runs_can_be_canceled_paged_and_filtered(pool: PgPool) {
    let stack = stack(pool).await;
    let ask = json!({ "assignees": [{ "user": "bob" }] });
    let flow = stack.flow("alice", sequence(json!({}), &[ask])).await;
    let mut started = Vec::new();
    for _ in 0..3 {
        started.push(stack.start("alice", &flow, None).await);
    }
    stack.run().await;
    let cancel = format!("{}/cancel", started[0]);
    let run = stack.ok("alice", "POST", &cancel, Value::Null).await;
    assert_eq!(run["status"], "canceled");
    assert!(run["error"].as_str().unwrap().contains("alice"));
    let (status, _) = stack.send("alice", "POST", &cancel, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks.as_array().unwrap().len(), 2);

    let id = |run: &Value| format!("/runs/{}", run["id"].as_str().unwrap());
    let uri = format!("{flow}/runs?limit=2");
    let page = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!([id(&page[0]), id(&page[1])], [&*started[2], &started[1]]);
    let before = page[1]["id"].as_str().unwrap();
    let uri = format!("{flow}/runs?limit=2&before={before}");
    let page = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(page.as_array().unwrap().len(), 1);
    let uri = format!("{flow}/runs?status=waiting");
    let waiting = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(waiting.as_array().unwrap().len(), 2);
}
