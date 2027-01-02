//! What starts flows by itself (WORKFLOW-04).

mod common;

use std::sync::atomic::Ordering;

use common::{move_to, sequence, set, stack};
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_workflow::{read_events, run_until_idle};

async fn in_use(stack: &common::Stack, user: &str, document: &str) {
    let uri = format!("/documents/{document}/status");
    let to = json!({ "to": "in_use" });
    let (status, answer) = stack.server.send(user, "POST", &uri, to).await;
    assert!(status.is_success(), "{answer}");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn filing_and_status_changes_start_flows_once(pool: PgPool) {
    let stack = stack(pool).await;
    let filed = json!({ "source": "filed", "folder": "/shared", "doc_type": "invoice" });
    let filed = stack
        .flow("alice", sequence(filed, &[set("seen", "yes")]))
        .await;
    let used = json!({ "source": "status_changed", "to": "in_use" });
    let used = stack
        .flow("alice", sequence(used, &[set("used", "yes")]))
        .await;

    let invoice = json!({ "title": "bill", "doc_type": "invoice" });
    let id = stack.document("alice", invoice).await;
    stack.document("alice", json!({ "title": "other" })).await;
    stack.run().await;
    let run = stack.latest_run("alice", &filed).await;
    assert_eq!(run["document"], id);
    assert_eq!(run["triggered_by"], "alice");
    assert_eq!(run["input"]["event"], "filed");
    assert_eq!(run["input"]["folder"], "/shared");
    assert!(stack.runs("alice", &used).await.is_empty());

    in_use(&stack, "alice", &id).await;
    // However often and by whomever the feed is read.
    stack.run().await;
    run_until_idle(&stack.another_engine()).await.unwrap();
    assert_eq!(stack.runs("alice", &filed).await.len(), 1);
    assert_eq!(stack.runs("alice", &used).await.len(), 1);
    let document = stack.see("alice", &id).await;
    assert_eq!(
        document["metadata"],
        json!({ "seen": "yes", "used": "yes" })
    );
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn the_feed_is_read_on_from_where_it_was_left(pool: PgPool) {
    let stack = stack(pool).await;
    // Before the flow existed.
    stack.document("alice", json!({ "title": "before" })).await;
    stack.run().await;
    let filed = sequence(json!({ "source": "filed" }), &[set("seen", "yes")]);
    let flow = stack.flow("alice", filed).await;

    // While no engine was running, and while the server did not answer.
    for n in 0..3 {
        stack
            .document("alice", json!({ "title": n.to_string() }))
            .await;
    }
    stack.line.down.store(true, Ordering::SeqCst);
    assert!(read_events(&stack.engine).await.is_err());
    stack.line.down.store(false, Ordering::SeqCst);
    let engines = [stack.another_engine(), stack.another_engine()];
    let (a, b) = tokio::join!(run_until_idle(&engines[0]), run_until_idle(&engines[1]));
    a.unwrap();
    b.unwrap();
    stack.run().await;
    assert_eq!(stack.runs("alice", &flow).await.len(), 3);

    // A server restored from a backup counts from a lower number again.
    sqlx::query("UPDATE feed SET seq = 1000")
        .execute(&stack.pool)
        .await
        .unwrap();
    stack.run().await;
    stack.document("alice", json!({ "title": "after" })).await;
    stack.run().await;
    assert_eq!(stack.runs("alice", &flow).await.len(), 4);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn flows_do_not_set_each_other_off_endlessly(pool: PgPool) {
    let stack = stack(pool).await;
    let filed = |folder: &str| json!({ "source": "filed", "folder": folder });
    let there = sequence(filed("/shared"), &[move_to("/done")]);
    let there = stack.flow("alice", there).await;
    let back = stack
        .flow("alice", sequence(filed("/done"), &[move_to("/shared")]))
        .await;

    let id = stack.document("alice", json!({ "title": "ball" })).await;
    stack.run().await;
    assert_eq!(stack.runs("alice", &there).await.len(), 1);
    assert_eq!(stack.runs("alice", &back).await.len(), 1);
    assert_eq!(stack.see("alice", &id).await["folder"], "/shared");
    let flow = stack.ok("alice", "GET", &there, Value::Null).await;
    let reason = flow["trigger_problem"]["reason"].as_str().unwrap();
    assert!(reason.contains("itself"), "{reason}");

    // What a person does starts them again.
    let uri = format!("/documents/{id}");
    for folder in ["/done", "/shared"] {
        let to = json!({ "folder": folder });
        stack.server.send("alice", "PATCH", &uri, to).await;
    }
    stack.run().await;
    assert!(stack.runs("alice", &there).await.len() > 1);
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn nothing_starts_for_documents_the_flow_may_not_see(pool: PgPool) {
    let stack = stack(pool).await;
    let filed = sequence(json!({ "source": "filed" }), &[set("seen", "yes")]);
    let flow = stack.flow("alice", filed).await;
    let id = stack.document("bob", json!({ "title": "draft" })).await;
    stack.run().await;
    assert!(stack.runs("alice", &flow).await.is_empty());
    let shown = stack.ok("alice", "GET", &flow, Value::Null).await;
    let reason = shown["trigger_problem"]["reason"].as_str().unwrap();
    assert!(reason.contains("may not see"), "{reason}");
    assert!(!reason.contains(&id));

    // Without somebody to act for, flows do not start either, and say so.
    stack.disable("alice").await;
    stack.document("bob", json!({ "title": "another" })).await;
    stack.run().await;
    let shown = stack.ok("admin", "GET", &flow, Value::Null).await;
    let reason = shown["trigger_problem"]["reason"].as_str().unwrap();
    assert!(reason.contains("responsible"), "{reason}");
}

#[sqlx::test(migrator = "strata_workflow::MIGRATOR")]
async fn schedules_fire_once_for_every_document_that_fits(pool: PgPool) {
    let stack = stack(pool).await;
    for (title, due) in [
        ("a", "2027-01-01"),
        ("b", "2027-06-01"),
        ("c", "2027-01-02"),
    ] {
        let body = json!({ "title": title, "metadata": { "due": due } });
        stack.document("alice", body).await;
    }
    let daily = json!({ "source": "schedule", "at": "07:00", "time_zone": "Europe/Berlin",
                        "folder": "/shared", "filter": "title:a OR title:c" });
    let ask = json!({ "assignees": [{ "user": "bob" }] });
    let flow = stack.flow("alice", sequence(daily, &[ask])).await;
    stack.run().await;
    assert!(stack.runs("alice", &flow).await.is_empty());

    let missed = || async {
        sqlx::query("UPDATE schedules SET next_at = now() - interval '3 days'")
            .execute(&stack.pool)
            .await
            .unwrap();
    };
    missed().await;
    let engines = [stack.another_engine(), stack.another_engine()];
    let (a, b) = tokio::join!(run_until_idle(&engines[0]), run_until_idle(&engines[1]));
    a.unwrap();
    b.unwrap();
    stack.run().await;
    let runs = stack.runs("alice", &flow).await;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["triggered_by"], Value::Null);

    // Both still wait for an answer; asking twice would not help.
    missed().await;
    stack.run().await;
    assert_eq!(stack.runs("alice", &flow).await.len(), 2);

    // Off means off.
    let off = format!("{flow}/enabled");
    stack.ok("alice", "PUT", &off, json!(false)).await;
    let planned: i64 = sqlx::query_scalar("SELECT count(*) FROM schedules")
        .fetch_one(&stack.pool)
        .await
        .unwrap();
    assert_eq!(planned, 0);
}
