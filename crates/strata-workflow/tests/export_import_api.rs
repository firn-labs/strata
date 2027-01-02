//! End-to-end tests for flow export and import (WORKFLOW-07).
//!
//! The round-trip guarantee is contractual: a flow exported from one engine
//! and imported into a second must export identically there and execute
//! with the same step trace. These tests drive two real engines to prove
//! exactly that.

mod common;

use axum::Router;
use axum::http::StatusCode;
use common::{Stack, move_to, schema, send, sequence, set, stack};
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_workflow::{app, run_until_idle};

/// Another engine with a database of its own.
async fn second(stack: &Stack) -> Router {
    let pool = schema(&stack.pool, "second").await;
    strata_workflow::MIGRATOR.run(&pool).await.unwrap();
    app(stack.engine_on(pool))
}

fn invoice_flow() -> Value {
    json!({
        "name": "Incoming invoices",
        "owner": "accounting",
        "nodes": [
            { "id": "start", "kind": "trigger", "config": { "source": "manual" } },
            { "id": "big?", "kind": "condition",
              "config": { "input": "amount", "operator": "greater_than", "value": 1000 } },
            { "id": "mark", "kind": "step", "config": set("check", "yes") },
            { "id": "file", "kind": "step", "config": move_to("/done") }
        ],
        "edges": [
            { "from": "start", "to": "big?" },
            { "from": "big?", "to": "mark", "branch": "true" },
            { "from": "big?", "to": "file", "branch": "false" }
        ]
    })
}

async fn import(router: &Router, query: &str, envelope: &Value) -> (StatusCode, Value) {
    let uri = format!("/flows/import{query}");
    send(router, "admin", "POST", &uri, envelope.clone()).await
}

async fn export(router: &Router) -> Value {
    let (status, envelope) = send(router, "admin", "GET", "/flows/export", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    envelope
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn exports_wrap_flows_in_the_versioned_envelope(pool: PgPool) {
    let stack = stack(pool).await;
    let uri = stack.flow("alice", invoice_flow()).await;
    let mut other = sequence(json!({}), &[set("a", "1")]);
    other["name"] = json!("Archive sweep");
    stack.flow("bob", other).await;

    let envelope = export(&app(stack.engine.clone())).await;
    assert_eq!(envelope["format"], "strata-flows");
    assert_eq!(envelope["version"], 2);
    // Deterministic order: by name.
    assert_eq!(envelope["flows"][0]["name"], "Archive sweep");
    assert_eq!(envelope["flows"][1]["name"], "Incoming invoices");
    // Only what defines the flow, nothing about this installation.
    let keys: Vec<_> = envelope["flows"][0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["edges", "id", "name", "nodes", "owner"]);

    // Everybody else gets what they may see.
    let mine = stack.ok("alice", "GET", "/flows/export", Value::Null).await;
    assert_eq!(mine["flows"].as_array().unwrap().len(), 1);
    let single = stack
        .ok("alice", "GET", &format!("{uri}/export"), Value::Null)
        .await;
    assert_eq!(single, mine);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_round_trip_preserves_definitions_and_behavior(pool: PgPool) {
    let stack = stack(pool).await;
    let uri = stack.flow("admin", invoice_flow()).await;
    let source = app(stack.engine.clone());
    let exported = export(&source).await;

    let pool = schema(&stack.pool, "second").await;
    strata_workflow::MIGRATOR.run(&pool).await.unwrap();
    let engine = stack.engine_on(pool);
    let target = app(engine.clone());
    let (status, report) = import(&target, "", &exported).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["imported"], json!([exported["flows"][0]["id"]]));
    assert_eq!(export(&target).await, exported);

    // Nothing acts on documents until somebody takes the flow on.
    let (_, flow) = send(&target, "admin", "GET", &uri, Value::Null).await;
    assert_eq!(flow["enabled"], false);
    assert_eq!(flow["responsible"], Value::Null);
    let on = format!("{uri}/enabled");
    let (status, flow) = send(&target, "admin", "PUT", &on, json!(true)).await;
    assert_eq!(status, StatusCode::OK, "{flow}");
    assert_eq!(flow["responsible"], "admin");

    for amount in [5000, 20] {
        let mut traces = Vec::new();
        for (router, engine) in [(&source, &stack.engine), (&target, &engine)] {
            let id = stack.document("admin", json!({ "title": "bill" })).await;
            let body = json!({ "trigger": "start", "document": id, "input": { "amount": amount } });
            let (status, run) = send(router, "admin", "POST", &format!("{uri}/runs"), body).await;
            assert_eq!(status, StatusCode::CREATED, "{run}");
            run_until_idle(engine).await.unwrap();
            let run = format!("/runs/{}", run["id"].as_str().unwrap());
            let (_, run) = send(router, "admin", "GET", &run, Value::Null).await;
            assert_eq!(run["status"], "completed");
            let trace = run["trace"].as_array().unwrap();
            let steps = trace.iter();
            traces.push(
                steps
                    .map(|s| json!([s["node"], s["kind"], s["config"], s["outcome"]]))
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(traces[0], traces[1]);
    }
}

/// What engines wrote before there were settings that mean something.
#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn exports_of_version_1_stay_importable(pool: PgPool) {
    let stack = stack(pool).await;
    let id = "11111111-1111-4111-8111-111111111111";
    let envelope = json!({ "format": "strata-flows", "version": 1, "flows": [{
        "id": id, "name": "Old", "owner": "accounting",
        "nodes": [
            { "id": "upload", "kind": "trigger", "config": { "source": "capture" } },
            { "id": "file", "kind": "step", "config": { "action": "move", "target": "x/" } }
        ],
        "edges": [{ "from": "upload", "to": "file" }]
    }] });
    let router = app(stack.engine.clone());
    let (status, report) = import(&router, "", &envelope).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["imported"], json!([id]));
    // It says what to correct before the flow can be switched on.
    assert_eq!(report["problems"][id].as_array().unwrap().len(), 2);
    let on = format!("/flows/{id}/enabled");
    let (status, _) = stack.send("admin", "PUT", &on, json!(true)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn imports_reject_foreign_formats_and_unknown_versions(pool: PgPool) {
    let stack = stack(pool).await;
    let router = app(stack.engine.clone());
    for (format, version, hint) in [
        ("acme-flows", 1, "acme-flows"),
        ("strata-flows", 99, "version"),
        ("strata-flows", 0, "version"),
    ] {
        let envelope = json!({ "format": format, "version": version, "flows": [] });
        let (status, body) = import(&router, "", &envelope).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["error"].as_str().unwrap().contains(hint));
    }
    let (status, _) = stack
        .send("alice", "POST", "/flows/import", json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn a_broken_or_repeated_flow_rejects_the_whole_import(pool: PgPool) {
    let stack = stack(pool).await;
    stack.flow("alice", invoice_flow()).await;
    let exported = export(&app(stack.engine.clone())).await;
    let target = second(&stack).await;

    let broken = json!({
        "id": uuid::Uuid::nil(), "name": "broken", "owner": "qa",
        "nodes": [{ "id": "start", "kind": "trigger" }],
        "edges": [{ "from": "start", "to": "nowhere" }]
    });
    for (flow, hint) in [
        (broken, "nowhere"),
        (exported["flows"][0].clone(), "more than once"),
    ] {
        let mut envelope = exported.clone();
        envelope["flows"].as_array_mut().unwrap().push(flow);
        let (status, body) = import(&target, "", &envelope).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body["error"].as_str().unwrap().contains(hint));
    }
    let (_, all) = send(&target, "admin", "GET", "/flows", Value::Null).await;
    assert_eq!(all, json!([]));
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn conflicting_imports_fail_replace_or_skip_explicitly(pool: PgPool) {
    let stack = stack(pool).await;
    let uri = stack.flow("alice", invoice_flow()).await;
    let router = app(stack.engine.clone());
    let mut envelope = export(&router).await;
    let id = envelope["flows"][0]["id"].clone();

    let (status, body) = import(&router, "", &envelope).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["error"].as_str().unwrap().contains("on_conflict"));

    // What is the same already stays as it is.
    let (_, report) = import(&router, "?on_conflict=replace", &envelope).await;
    assert_eq!(report["skipped"], json!([id]));
    let flow = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(flow["enabled"], true);

    envelope["flows"][0]["name"] = json!("Incoming invoices v2");
    let (_, report) = import(&router, "?on_conflict=skip", &envelope).await;
    assert_eq!(report["skipped"], json!([id]));
    let flow = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(flow["name"], "Incoming invoices");

    let (_, report) = import(&router, "?on_conflict=replace", &envelope).await;
    assert_eq!(report["replaced"], json!([id]));
    let flow = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(flow["name"], "Incoming invoices v2");
    assert_eq!(flow["version"], 2);
    assert_eq!(flow["enabled"], false);
    assert_eq!(flow["responsible"], Value::Null);

    // A deleted flow can be brought back from an export.
    stack.ok("alice", "DELETE", &uri, Value::Null).await;
    let (status, report) = import(&router, "", &envelope).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["imported"], json!([id]));
    let flow = stack.ok("admin", "GET", &uri, Value::Null).await;
    assert_eq!(flow["version"], 3);
}
