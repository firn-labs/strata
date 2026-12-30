//! End-to-end tests for reading the text of uploaded files (CAPTURE-07).
//! They need `pdftotext`, like the server itself.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::{AppState, OperatorKey, StorageBackend, extract_next};
use strata_storage::MemoryProvider;

async fn server(pool: &PgPool) -> Server {
    let backend = StorageBackend {
        name: "memory".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(MemoryProvider::default()),
    };
    let state = AppState::with_storage(pool.clone(), vec![backend], OperatorKey::generate());
    common::serve(pool, state).await
}

/// A page that says `text`, without the parts readers can do without.
fn pdf(text: &str) -> Vec<u8> {
    let content = format!("BT /F 12 Tf 50 700 Td ({text}) Tj ET");
    format!(
        "%PDF-1.4\n\
         1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n\
         2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj\n\
         3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R\
         /Resources<</Font<</F 5 0 R>>>>>> endobj\n\
         4 0 obj <</Length {}>> stream\n{content}\nendstream endobj\n\
         5 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica>> endobj\n\
         trailer <</Root 1 0 R>>\n%%EOF\n",
        content.len()
    )
    .into_bytes()
}

async fn create(server: &Server) -> String {
    let body = common::filed(json!({ "title": "file" }));
    let (_, doc) = server.send("alice", "POST", "/documents", body).await;
    doc["id"].as_str().unwrap().to_owned()
}

async fn upload(server: &Server, id: &str, content_type: &str, content: impl Into<Body>) {
    let request = Request::put(format!("/documents/{id}/content"))
        .header(common::USER, "alice")
        .header("content-type", content_type)
        .body(content.into())
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn extract_all(server: &Server) {
    while extract_next(&server.state).await.unwrap() {}
}

async fn outcome(server: &Server, id: &str) -> Value {
    let uri = format!("/documents/{id}");
    server.send("alice", "GET", &uri, Value::Null).await.1["text"].clone()
}

async fn hits(server: &Server, query: &str) -> Value {
    let uri = format!("/search?{query}");
    server.send("alice", "GET", &uri, Value::Null).await.1["total"].clone()
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn documents_are_found_by_what_their_files_say(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server).await;
    assert_eq!(outcome(&server, &id).await, Value::Null);
    upload(&server, &id, "application/pdf", pdf("Quarterly turbine")).await;
    assert_eq!(outcome(&server, &id).await, "pending");
    assert_eq!(hits(&server, "filter=text:pending").await, 1);
    extract_all(&server).await;
    assert_eq!(outcome(&server, &id).await, "stored");
    assert_eq!(hits(&server, "text=turbine").await, 1);

    // The text follows the version in force.
    upload(&server, &id, "text/plain", "Kantine").await;
    extract_all(&server).await;
    assert_eq!(hits(&server, "text=turbine").await, 0);
    assert_eq!(hits(&server, "text=kantine").await, 1);
    let uri = format!("/documents/{id}/versions/1/restore");
    server.send("alice", "POST", &uri, json!({})).await;
    extract_all(&server).await;
    assert_eq!(hits(&server, "text=turbine").await, 1);

    let uri = format!("/documents/{id}/text");
    let (_, text) = server.send("alice", "GET", &uri, Value::Null).await;
    assert_eq!(text["extracted_by"], "text-extraction");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn what_cannot_be_read_is_reported_and_loses_outdated_text(pool: PgPool) {
    let server = server(&pool).await;
    for (content_type, content, expected) in [
        ("application/pdf", pdf(""), "empty"),
        ("application/pdf", b"%PDF-1.4 broken".to_vec(), "failed"),
        ("image/png", b"\x89PNG\r\n\x1a\n".to_vec(), "unsupported"),
    ] {
        let id = create(&server).await;
        upload(&server, &id, "text/plain", "earlier").await;
        extract_all(&server).await;
        assert_eq!(hits(&server, "text=earlier").await, 1);
        upload(&server, &id, content_type, content).await;
        extract_all(&server).await;
        assert_eq!(outcome(&server, &id).await, expected);
        assert_eq!(hits(&server, "text=earlier").await, 0);
        let query = format!("filter=text:{expected}");
        assert_eq!(hits(&server, &query).await, 1);
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn text_supplied_by_others_stays(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server).await;
    upload(&server, &id, "image/png", "scan").await;
    let uri = format!("/documents/{id}/text");
    let body = json!({ "text": "recognized elsewhere" });
    let (status, _) = server.send("alice", "PUT", &uri, body).await;
    assert_eq!(status, StatusCode::OK);
    extract_all(&server).await;
    assert_eq!(outcome(&server, &id).await, "stored");
    assert_eq!(hits(&server, "text=elsewhere").await, 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn interrupted_attempts_are_repeated_but_not_forever(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server).await;
    upload(&server, &id, "text/plain", "stubborn").await;
    let interrupt = |attempts: i32| {
        sqlx::query(
            "INSERT INTO text_extractions
             SELECT id, 1, 'running', $1, now() - INTERVAL '1 hour' FROM documents
             ON CONFLICT (document) DO UPDATE
                 SET outcome = 'running', attempts = $1, at = EXCLUDED.at",
        )
        .bind(attempts)
        .execute(&pool)
    };
    interrupt(1).await.unwrap();
    assert_eq!(outcome(&server, &id).await, "pending");
    extract_all(&server).await;
    assert_eq!(outcome(&server, &id).await, "stored");
    interrupt(3).await.unwrap();
    extract_all(&server).await;
    assert_eq!(outcome(&server, &id).await, "failed");
}
