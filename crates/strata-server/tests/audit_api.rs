//! End-to-end tests for the audit trail (STORE-12).

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::Server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::{AppState, OperatorKey, StorageBackend};
use strata_storage::MemoryProvider;

async fn server(pool: PgPool) -> Server {
    let backend = StorageBackend {
        name: "memory".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(MemoryProvider::new()),
    };
    let key = OperatorKey::generate();
    common::serve(
        &pool,
        AppState::with_storage(pool.clone(), vec![backend], key),
    )
    .await
}

async fn send(
    server: &Server,
    method: &str,
    uri: &str,
    user: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(common::USER, user)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn create(server: &Server, classification: &str) -> String {
    let body = common::filed(json!({ "title": "file", "classification": classification }));
    let (status, doc) = send(server, "POST", "/documents", "alice", body).await;
    assert_eq!(status, StatusCode::CREATED);
    format!("/documents/{}", doc["id"].as_str().unwrap())
}

async fn trail(server: &Server, doc: &str) -> Vec<Value> {
    let uri = format!("{doc}/audit");
    let (status, entries) = send(server, "GET", &uri, "alice", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{entries}");
    entries.as_array().unwrap().clone()
}

fn actions(entries: &[Value]) -> Vec<&str> {
    entries
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect()
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn changes_are_recorded_with_who_and_what(pool: PgPool) {
    let server = server(pool).await;
    let doc = create(&server, "internal").await;
    let content = format!("{doc}/content");
    send(&server, "PUT", &content, "alice", json!("v1")).await;
    send(&server, "PATCH", &doc, "alice", json!({ "title": "new" })).await;
    let status = format!("{doc}/status");
    send(&server, "POST", &status, "alice", json!({ "to": "in_use" })).await;
    send(&server, "PATCH", &doc, "bob", json!({ "team": "sales" })).await;

    let entries = trail(&server, &doc).await;
    assert_eq!(
        actions(&entries),
        [
            "document.created",
            "version.created",
            "document.updated",
            "status.changed",
            "document.updated"
        ]
    );
    assert_eq!(
        entries[2]["details"],
        json!({ "title": { "from": "file", "to": "new" } })
    );
    assert_eq!(entries[4]["actor"], "bob");

    // Pages continue where the last one ended.
    let uri = format!("{doc}/audit?after={}", entries[3]["seq"]);
    let (_, rest) = send(&server, "GET", &uri, "alice", Value::Null).await;
    assert_eq!(rest.as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn how_much_reading_is_recorded_follows_the_classification(pool: PgPool) {
    let server = server(pool).await;
    for (tier, expected) in [
        ("public", &[][..]),
        ("internal", &["content.read"]),
        ("confidential", &["document.read", "content.read"]),
    ] {
        let doc = create(&server, tier).await;
        let content = format!("{doc}/content");
        send(&server, "PUT", &content, "alice", json!("v1")).await;
        send(&server, "GET", &doc, "alice", Value::Null).await;
        send(&server, "GET", &content, "alice", Value::Null).await;

        let entries = trail(&server, &doc).await;
        let reads: Vec<_> = actions(&entries)
            .into_iter()
            .filter(|action| action.ends_with(".read"))
            .collect();
        assert_eq!(reads, expected, "{tier}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn only_the_owner_reads_the_trail_by_default(pool: PgPool) {
    let server = server(pool).await;
    let doc = create(&server, "internal").await;
    let status = format!("{doc}/status");
    send(&server, "POST", &status, "alice", json!({ "to": "in_use" })).await;
    let uri = format!("{doc}/audit");
    let (status, _) = send(&server, "GET", &uri, "bob", Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn policy_and_access_changes_are_recorded(pool: PgPool) {
    let server = server(pool.clone()).await;
    let (_, policy) = send(&server, "GET", "/policy/status", "admin", Value::Null).await;
    send(&server, "PUT", "/policy/status", "admin", policy).await;
    let (_, dossier) = send(
        &server,
        "POST",
        "/dossiers",
        "alice",
        json!({ "name": "d" }),
    )
    .await;
    let acl = json!({ "view": ["anyone"], "edit": ["owner"], "manage": ["owner"] });
    let uri = format!("/dossiers/{}/acl", dossier["id"].as_str().unwrap());
    let (status, _) = send(&server, "PUT", &uri, "alice", acl).await;
    assert_eq!(status, StatusCode::OK);

    let logged: Vec<(String, String)> =
        sqlx::query_as("SELECT actor, action FROM audit_log ORDER BY seq")
            .fetch_all(&pool)
            .await
            .unwrap();
    let logged: Vec<_> = logged
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(
        logged,
        [
            ("admin", "setting.replaced"),
            ("alice", "dossier.created"),
            ("alice", "dossier.acl_replaced")
        ]
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn evidence_cannot_be_altered(pool: PgPool) {
    let server = server(pool.clone()).await;
    create(&server, "internal").await;
    for statement in [
        "UPDATE audit_log SET actor = 'mallory'",
        "DELETE FROM audit_log",
        "TRUNCATE audit_log",
        "DELETE FROM deletions",
    ] {
        let error = sqlx::query(statement).execute(&pool).await.unwrap_err();
        assert!(error.to_string().contains("append-only"), "{error}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn unstorable_text_is_the_callers_mistake(pool: PgPool) {
    let server = server(pool).await;
    let body = json!({ "title": "nul \u{0} byte" });
    let (status, _) = send(&server, "POST", "/documents", "alice", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
