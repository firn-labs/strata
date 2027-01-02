//! Creating, changing, and sharing flows (WORKFLOW-01, WORKFLOW-03).

mod common;

use axum::http::StatusCode;
use common::{move_to, sequence, set, stack};
use serde_json::{Value, json};
use sqlx::PgPool;

/// The body to save a flow again.
fn edited(flow: &Value, change: impl FnOnce(&mut Value)) -> Value {
    let mut body = json!({});
    for key in ["version", "name", "owner", "nodes", "edges"] {
        body[key] = flow[key].clone();
    }
    change(&mut body);
    body
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn changes_make_versions_and_outdated_ones_are_refused(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = sequence(json!({}), &[set("a", "1")]);
    let uri = stack.flow("alice", flow).await;
    let first = stack.ok("alice", "GET", &uri, Value::Null).await;
    assert_eq!(first["version"], 1);
    assert_eq!(first["enabled"], true);
    assert_eq!(first["level"], "edit");

    let body = edited(&first, |flow| flow["nodes"][1]["config"] = set("a", "2"));
    let second = stack.ok("alice", "PUT", &uri, body.clone()).await;
    assert_eq!(second["version"], 2);
    // Somebody who still looks at version 1 must not overwrite version 2.
    let (status, answer) = stack.send("alice", "PUT", &uri, body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(answer["error"].as_str().unwrap().contains("version 2"));
    // Saving without a change is not a version.
    let same = stack
        .ok("alice", "PUT", &uri, edited(&second, |_| ()))
        .await;
    assert_eq!(same["version"], 2);

    let versions = format!("{uri}/versions");
    let history = stack.ok("alice", "GET", &versions, Value::Null).await;
    assert_eq!(history[0]["version"], 2);
    assert_eq!(history[1]["version"], 1);
    let old = stack
        .ok("alice", "GET", &format!("{versions}/1"), Value::Null)
        .await;
    assert_eq!(old["nodes"], first["nodes"]);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn flows_are_only_for_those_who_were_given_access(pool: PgPool) {
    let stack = stack(pool).await;
    stack.account("carol", &["accounting"]).await;
    let uri = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let flow = stack.ok("alice", "GET", &uri, Value::Null).await;
    let body = edited(&flow, |flow| flow["name"] = json!("Mine now"));
    let runs = format!("{uri}/runs");
    let start = json!({ "trigger": "start" });

    for (method, uri, body) in [
        ("GET", uri.clone(), Value::Null),
        ("PUT", uri.clone(), body.clone()),
        ("DELETE", uri.clone(), Value::Null),
        ("PUT", format!("{uri}/access"), json!({})),
        ("PUT", format!("{uri}/enabled"), json!(false)),
        ("PUT", format!("{uri}/responsible"), Value::Null),
        ("GET", format!("{uri}/versions"), Value::Null),
        ("GET", format!("{uri}/export"), Value::Null),
        ("GET", runs.clone(), Value::Null),
        ("POST", runs.clone(), start.clone()),
    ] {
        let (status, _) = stack.send("bob", method, &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    let listed = stack.ok("bob", "GET", "/flows", Value::Null).await;
    assert_eq!(listed, json!([]));

    let access = json!({ "run": [{ "group": "accounting" }], "edit": [{ "user": "alice" }] });
    stack
        .ok("alice", "PUT", &format!("{uri}/access"), access)
        .await;
    let seen = stack.ok("carol", "GET", &uri, Value::Null).await;
    assert_eq!(seen["level"], "run");
    assert_eq!(seen.get("access"), None);
    stack.ok("carol", "POST", &runs, start).await;
    for (method, uri, body) in [
        ("PUT", uri.clone(), body),
        ("DELETE", uri.clone(), Value::Null),
        ("PUT", format!("{uri}/responsible"), Value::Null),
    ] {
        let (status, _) = stack.send("carol", method, &uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    // Administrators manage all flows.
    let seen = stack.ok("admin", "GET", &uri, Value::Null).await;
    assert_eq!(seen["level"], "edit");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn whoever_changes_what_a_flow_does_answers_for_it(pool: PgPool) {
    let stack = stack(pool).await;
    let uri = stack
        .flow("alice", sequence(json!({}), &[set("a", "1")]))
        .await;
    let access = json!({ "edit": [{ "user": "alice" }, { "user": "bob" }] });
    stack
        .ok("alice", "PUT", &format!("{uri}/access"), access)
        .await;

    // A new name changes nothing about what it may do.
    let flow = stack.ok("bob", "GET", &uri, Value::Null).await;
    let renamed = edited(&flow, |flow| flow["name"] = json!("Better name"));
    let flow = stack.ok("bob", "PUT", &uri, renamed).await;
    assert_eq!(flow["responsible"], "alice");
    assert_eq!(flow["saved_by"], "bob");

    let changed = edited(&flow, |flow| {
        flow["nodes"][1]["config"] = move_to("/done");
    });
    let flow = stack.ok("bob", "PUT", &uri, changed).await;
    assert_eq!(flow["responsible"], "bob");

    // So Bob cannot reach Alice's draft through a flow that was hers.
    let draft = stack.document("alice", json!({ "title": "draft" })).await;
    stack.start("alice", &uri, Some(&draft)).await;
    stack.run().await;
    let run = stack.latest_run("alice", &uri).await;
    assert_eq!(run["status"], "failed");
    assert_eq!(run["responsible"], "bob");
    assert_eq!(stack.see("alice", &draft).await["folder"], "/shared");

    let flow = stack
        .ok("alice", "PUT", &format!("{uri}/responsible"), Value::Null)
        .await;
    assert_eq!(flow["responsible"], "alice");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn mistakes_show_up_when_saving(pool: PgPool) {
    let stack = stack(pool).await;
    let flow = sequence(
        json!({ "source": "filed", "foldr": "/a" }),
        &[json!({ "action": "shred" })],
    );
    let (status, answer) = stack.send("alice", "POST", "/flows", flow).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let problems = answer["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 2, "{answer}");

    for assignee in [json!({ "user": "nobody" }), json!({ "group": "nothing" })] {
        let flow = sequence(json!({}), &[json!({ "assignees": [assignee] })]);
        let (status, answer) = stack.send("alice", "POST", "/flows", flow).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(answer["error"].as_str().unwrap().contains("there is no"));
    }
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn deleting_a_flow_ends_its_runs_and_tasks(pool: PgPool) {
    let stack = stack(pool).await;
    let ask = json!({ "assignees": [{ "user": "bob" }] });
    let uri = stack.flow("alice", sequence(json!({}), &[ask])).await;
    stack.start("alice", &uri, None).await;
    stack.run().await;
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks.as_array().unwrap().len(), 1);

    stack.ok("alice", "DELETE", &uri, Value::Null).await;
    let (status, _) = stack.send("alice", "GET", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let tasks = stack.ok("bob", "GET", "/tasks", Value::Null).await;
    assert_eq!(tasks, json!([]));
    let status: String = sqlx::query_scalar("SELECT status FROM runs")
        .fetch_one(&stack.pool)
        .await
        .unwrap();
    assert_eq!(status, "canceled");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn the_core_server_decides_who_a_caller_is(pool: PgPool) {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    let stack = stack(pool).await;
    let (status, _) = stack.send("stranger", "GET", "/flows", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A browser session works too, but not for changes from other pages.
    let flow = sequence(json!({}), &[set("a", "1")]).to_string();
    sqlx::query("UPDATE tokens SET kind = 'session' WHERE user_name = 'alice'")
        .execute(&stack.core_pool().await)
        .await
        .unwrap();
    for (site, expected) in [
        ("same-origin", StatusCode::CREATED),
        ("cross-site", StatusCode::FORBIDDEN),
    ] {
        let request = Request::post("/flows")
            .header("cookie", "strata_session=token of alice")
            .header("sec-fetch-site", site)
            .header("content-type", "application/json")
            .body(Body::from(flow.clone()))
            .unwrap();
        let response = strata_workflow::app(stack.engine.clone())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{site}");
    }
}

/// An installation from before this version is taken along without starting
/// to do things on its own.
#[sqlx::test(migrations = false)]
async fn flows_and_runs_from_before_are_kept_but_off(pool: PgPool) {
    let run = |sql: &'static str| sqlx::raw_sql(sql).execute(&pool);
    run(include_str!("../migrations/0001_initial.sql"))
        .await
        .unwrap();
    run(
        r#"INSERT INTO flows VALUES ('00000000-0000-0000-0000-000000000001',
               '{"id": "00000000-0000-0000-0000-000000000001", "name": "Old", "owner": "x",
                 "nodes": [{"id": "up", "kind": "trigger", "config": {"source": "capture"}}],
                 "edges": []}');
           INSERT INTO runs (id, flow, status, record)
           VALUES ('00000000-0000-0000-0000-000000000002',
               '00000000-0000-0000-0000-000000000001', 'completed',
               '{"id": "00000000-0000-0000-0000-000000000002",
                 "flow": "00000000-0000-0000-0000-000000000001",
                 "triggered_by": "carol", "trigger_node": "up", "input": {"amount": 5},
                 "status": "completed", "started_at": "2026-12-01T10:00:00Z",
                 "finished_at": "2026-12-01T10:00:01Z",
                 "steps": [{"seq": 0, "node": "up", "kind": "trigger", "config": {},
                            "outcome": {"result": "triggered"},
                            "started_at": "2026-12-01T10:00:00Z",
                            "finished_at": "2026-12-01T10:00:01Z"}]}');"#,
    )
    .await
    .unwrap();
    run(include_str!("../migrations/0002_runs_that_last.sql"))
        .await
        .unwrap();
    run(include_str!("../migrations/0003_integrations.sql"))
        .await
        .unwrap();

    let stack = stack(pool.clone()).await;
    let flows = stack.ok("admin", "GET", "/flows", Value::Null).await;
    assert_eq!(flows[0]["name"], "Old");
    assert_eq!(flows[0]["enabled"], false);
    assert_eq!(flows[0]["responsible"], Value::Null);
    assert!(
        flows[0]["problems"][0]
            .as_str()
            .unwrap()
            .contains("capture")
    );
    let uri = "/flows/00000000-0000-0000-0000-000000000001";
    let run = stack.latest_run("admin", uri).await;
    assert_eq!(run["triggered_by"], "carol");
    assert_eq!(run["input"]["amount"], 5);
    assert_eq!(run["trace"][0]["outcome"]["result"], "triggered");
    let (status, _) = stack
        .send("admin", "PUT", &format!("{uri}/enabled"), json!(true))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
