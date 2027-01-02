//! Approvals: who is asked, who counts, and how the run goes on
//! (WORKFLOW-04).

mod common;

use axum::http::StatusCode;
use common::{Stack, move_to, set, stack, visited};
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_workflow::run_until_idle;

/// Carol's group approves; after three days, Bob may as well.
fn approval() -> Value {
    json!({
        "name": "Approval",
        "nodes": [
            { "id": "start", "kind": "trigger" },
            { "id": "ask", "kind": "approval", "config": {
                "assignees": [{ "group": "accounting" }], "instructions": "Is this right?",
                "due_days": 3, "escalate_to": [{ "user": "bob" }] } },
            { "id": "yes", "kind": "step", "config": move_to("/done") },
            { "id": "no", "kind": "step", "config": set("result", "rejected") }
        ],
        "edges": [
            { "from": "start", "to": "ask" },
            { "from": "ask", "to": "yes", "branch": "approved" },
            { "from": "ask", "to": "no", "branch": "rejected" }
        ]
    })
}

/// A run that waits for an answer: the flow, the document, and the path of
/// the task.
async fn waiting(stack: &Stack) -> (String, String, String) {
    stack.account("carol", &["accounting"]).await;
    let flow = stack.flow("alice", approval()).await;
    let id = stack.document("alice", json!({ "title": "bill" })).await;
    stack.start("alice", &flow, Some(&id)).await;
    stack.run().await;
    let tasks = stack.ok("carol", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks[0]["flow_name"], "Approval");
    assert_eq!(tasks[0]["instructions"], "Is this right?");
    assert_eq!(tasks[0]["document"], id);
    assert_eq!(tasks[0]["overdue"], false);
    let task = format!("/tasks/{}", tasks[0]["id"].as_str().unwrap());
    (flow, id, task)
}

fn answer(decision: &str) -> Value {
    json!({ "decision": decision, "comment": " because " })
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_restart_while_waiting_loses_nothing(pool: PgPool) {
    let stack = stack(pool).await;
    let (flow, id, task) = waiting(&stack).await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "waiting");
    assert_eq!(run["waiting_for"], json!([{ "group": "accounting" }]));

    // Another engine process, with nothing but the database.
    let engine = stack.another_engine();
    let router = strata_workflow::app(engine.clone());
    let uri = format!("{task}/decision");
    let (status, decided) = common::send(&router, "carol", "POST", &uri, answer("approved")).await;
    assert_eq!(status, StatusCode::OK, "{decided}");
    assert_eq!(decided["decided_by"], "carol");
    run_until_idle(&engine).await.unwrap();

    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["status"], "completed");
    assert_eq!(visited(&run), ["start", "ask", "yes"]);
    let outcome = &run["trace"][1]["outcome"];
    assert_eq!(
        *outcome,
        json!({ "result": "answered", "branch": "approved", "by": "carol", "comment": "because" })
    );
    assert_eq!(stack.see("alice", &id).await["folder"], "/done");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn rejecting_takes_the_other_branch(pool: PgPool) {
    let stack = stack(pool).await;
    let (flow, id, task) = waiting(&stack).await;
    let uri = format!("{task}/decision");
    stack.ok("carol", "POST", &uri, answer("rejected")).await;
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(visited(&run), ["start", "ask", "no"]);
    let document = stack.see("alice", &id).await;
    assert_eq!(document["metadata"]["result"], "rejected");
    assert_eq!(document["folder"], "/shared");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn of_two_answers_the_first_one_counts(pool: PgPool) {
    let stack = stack(pool).await;
    let (flow, _, task) = waiting(&stack).await;
    stack.account("dave", &["accounting"]).await;
    let uri = format!("{task}/decision");
    let (carol, dave) = tokio::join!(
        stack.send("carol", "POST", &uri, answer("approved")),
        stack.send("dave", "POST", &uri, answer("rejected")),
    );
    let (winner, loser) = match carol.0 {
        StatusCode::OK => ("approved", dave),
        _ => ("rejected", carol),
    };
    assert_eq!(loser.0, StatusCode::CONFLICT);
    assert!(loser.1["error"].as_str().unwrap().contains("already"));
    stack.run().await;
    let run = stack.latest_run("alice", &flow).await;
    assert_eq!(run["steps"], 3);
    assert_eq!(run["trace"][1]["outcome"]["branch"], winner);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn tasks_are_only_for_those_who_are_asked(pool: PgPool) {
    let stack = stack(pool).await;
    let (_, _, task) = waiting(&stack).await;
    let uri = format!("{task}/decision");
    // Neither the flow's editor nor an administrator decides for others.
    for user in ["alice", "admin", "bob"] {
        let tasks = stack.ok(user, "GET", "/tasks", Value::Null).await;
        assert_eq!(tasks, json!([]), "{user}");
        let (status, _) = stack.send(user, "GET", &task, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{user}");
        let (status, _) = stack.send(user, "POST", &uri, answer("approved")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{user}");
    }

    sqlx::query("UPDATE tasks SET due_at = now() - interval '1 minute'")
        .execute(&stack.pool)
        .await
        .unwrap();
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks[0]["overdue"], true);
    // Those who were asked first still may.
    let tasks = stack.ok("carol", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks.as_array().unwrap().len(), 1);
    stack.ok("bob", "POST", &uri, answer("approved")).await;
}
