//! End-to-end tests for content versions (STORE-11), large uploads, and the
//! guarantees around them: nothing is overwritten, nothing damaged is served
//! as if it were fine, and everything survives a restart.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use common::Server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::{AppState, OperatorKey, StorageBackend};
use strata_storage::LocalFsProvider;

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const PDF: &[u8] = b"%PDF-1.7\nfirst";
const MB: usize = 1024 * 1024;

fn state(pool: &PgPool, root: &Path) -> AppState {
    let backend = StorageBackend {
        name: "local".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(LocalFsProvider::new(root)),
    };
    let key = OperatorKey::from_hex(KEY).unwrap();
    AppState::with_storage(pool.clone(), vec![backend], key)
}

async fn server(pool: &PgPool, root: &Path) -> Server {
    common::serve(pool, state(pool, root)).await
}

async fn raw(server: &Server, request: Request<Body>) -> (StatusCode, HeaderMap, Bytes) {
    let response = server.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (parts.status, parts.headers, bytes)
}

/// A request from alice; retention belongs to the administrator.
fn request(method: &str, uri: &str, body: Body) -> Request<Body> {
    let user = if uri.starts_with("/retention") {
        "admin"
    } else {
        "alice"
    };
    Request::builder()
        .method(method)
        .uri(uri)
        .header(common::USER, user)
        .body(body)
        .unwrap()
}

async fn send(server: &Server, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    let mut request = request(method, uri, Body::from(body.to_string()));
    let json = "application/json".parse().unwrap();
    request.headers_mut().insert("content-type", json);
    let (status, _, bytes) = raw(server, request).await;
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn get(server: &Server, uri: &str) -> (StatusCode, Value) {
    let (status, _, bytes) = raw(server, request("GET", uri, Body::empty())).await;
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn create(server: &Server, body: Value) -> String {
    let (status, doc) = send(server, "POST", "/documents", common::filed(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{doc}");
    format!("/documents/{}", doc["id"].as_str().unwrap())
}

async fn upload(server: &Server, doc: &str, query: &str, content: &[u8]) -> (StatusCode, Value) {
    let uri = format!("{doc}/content{query}");
    let request = request("PUT", &uri, Body::from(content.to_vec()));
    let (status, _, bytes) = raw(server, request).await;
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn download(server: &Server, uri: &str) -> Bytes {
    let (status, _, bytes) = raw(server, request("GET", uri, Body::empty())).await;
    assert_eq!(status, StatusCode::OK);
    bytes
}

/// Every file below `root`.
fn files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn uploads_add_versions_and_old_ones_can_be_restored(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let doc = create(&server, json!({ "title": "contract" })).await;

    let (status, record) = upload(&server, &doc, "", b"first").await;
    assert_eq!(status, StatusCode::OK, "{record}");
    assert_eq!(record["version"], 1);
    let (_, record) = upload(&server, &doc, "?comment=new%20price", b"second").await;
    assert_eq!(record["version"], 2);

    let first = format!("{doc}/versions/1/content");
    assert_eq!(download(&server, &format!("{doc}/content")).await, "second");
    assert_eq!(download(&server, &first).await, "first");

    let (status, record) = send(
        &server,
        "POST",
        &format!("{doc}/versions/1/restore"),
        json!({ "comment": "price was wrong" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{record}");
    assert_eq!(record["version"], 3);
    assert_eq!(download(&server, &format!("{doc}/content")).await, "first");

    let (_, versions) = get(&server, &format!("{doc}/versions")).await;
    let versions = versions.as_array().unwrap();
    assert_eq!(versions.len(), 3, "restoring keeps what came in between");
    assert_eq!(versions[1]["comment"], "new price");
    assert_eq!(versions[1]["created_by"], "alice");
    assert_eq!(versions[2]["restored_from"], 1);
    assert_eq!(versions[2]["sha256"], versions[0]["sha256"]);

    let (status, _) = get(&server, &format!("{doc}/versions/9/content")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn concurrent_uploads_each_get_their_own_version(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let doc = create(&server, json!({ "title": "busy" })).await;

    let uploads = (0..8).map(|i| {
        let (server, doc) = (server.clone(), doc.clone());
        async move { upload(&server, &doc, "", &[i]).await }
    });
    let mut numbers: Vec<_> = futures_util::future::join_all(uploads)
        .await
        .into_iter()
        .map(|(status, record)| {
            assert_eq!(status, StatusCode::OK, "{record}");
            record["version"].as_i64().unwrap()
        })
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=8).collect::<Vec<_>>());
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn everything_survives_a_restart(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let before = server(&pool, dir.path()).await;
    let body = json!({ "title": "deed", "classification": "strictly_confidential" });
    let doc = create(&before, body).await;
    upload(&before, &doc, "", b"signed").await;
    let (_, stored) = get(&before, &doc).await;
    drop(before);

    let after = server(&pool, dir.path()).await;
    let (status, loaded) = get(&after, &doc).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(loaded, stored);
    assert_eq!(download(&after, &format!("{doc}/content")).await, "signed");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_changed_operator_key_is_noticed(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&pool, dir.path());
    assert!(state.operator_key_matches().await.unwrap());
    assert!(state.operator_key_matches().await.unwrap());
    let other = AppState::new(pool);
    assert!(!other.operator_key_matches().await.unwrap());
}

/// `confidential` content is encrypted, `internal` content is not; both have
/// to pass through in one piece.
#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn large_files_roundtrip(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let content: Vec<u8> = (0..10 * MB + 7).map(|i| (i % 253) as u8).collect();
    for tier in ["internal", "confidential"] {
        let body = json!({ "title": "scan", "classification": tier });
        let doc = create(&server, body).await;
        let (status, record) = upload(&server, &doc, "", &content).await;
        assert_eq!(status, StatusCode::OK, "{record}");
        assert_eq!(record["content"]["size"], content.len());
        assert_eq!(record["content"]["encrypted"], tier == "confidential");
        assert!(download(&server, &format!("{doc}/content")).await == content);
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_upload_limit_is_enforced_without_leaving_traces(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = common::serve(&pool, state(&pool, dir.path()).max_upload_bytes(MB as u64)).await;
    let doc = create(&server, json!({ "title": "huge" })).await;

    let (status, _) = upload(&server, &doc, "", &vec![0; MB]).await;
    assert_eq!(status, StatusCode::OK, "the limit itself is allowed");
    let (status, _) = upload(&server, &doc, "", &vec![0; MB + 1]).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    // Sent in pieces, so that no length is announced up front.
    let pieces = (0..3).map(|_| Ok::<_, std::io::Error>(Bytes::from(vec![0; MB / 2])));
    let body = Body::from_stream(futures_util::stream::iter(pieces));
    let request = request("PUT", &format!("{doc}/content"), body);
    let (status, _, _) = raw(&server, request).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let (_, record) = get(&server, &doc).await;
    assert_eq!(record["version"], 1);
    assert_eq!(files(dir.path()).len(), 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn content_is_described_by_type_size_and_checksum(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let doc = create(&server, json!({ "title": "typed" })).await;
    let uri = format!("{doc}/content");

    for (declared, content, expected) in [
        ("application/octet-stream", PDF, "application/pdf"),
        ("text/plain", PDF, "application/pdf"),
        ("text/markdown", &b"# Heading"[..], "text/markdown"),
        (
            "application/octet-stream",
            b"???",
            "application/octet-stream",
        ),
    ] {
        let mut request = request("PUT", &uri, Body::from(content.to_vec()));
        let declared = declared.parse().unwrap();
        request.headers_mut().insert("content-type", declared);
        assert_eq!(raw(&server, request).await.0, StatusCode::OK);

        let download = self::request("GET", &uri, Body::empty());
        let (_, headers, body) = raw(&server, download).await;
        assert_eq!(headers["content-type"], expected);
        assert_eq!(headers["content-length"], content.len().to_string());
        assert_eq!(headers["content-disposition"], "attachment");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(body, content);
    }

    upload(&server, &doc, "", b"abc").await;
    let (_, record) = get(&server, &doc).await;
    assert_eq!(
        record["content"]["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn damaged_content_is_never_served_as_complete(pool: PgPool) {
    for tier in ["internal", "confidential"] {
        let dir = tempfile::tempdir().unwrap();
        let server = server(&pool, dir.path()).await;
        let body = json!({ "title": "bitrot", "classification": tier });
        let doc = create(&server, body).await;
        upload(&server, &doc, "", b"precious").await;

        let file = files(dir.path()).pop().unwrap();
        let mut bytes = std::fs::read(&file).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&file, bytes).unwrap();

        let request = request("GET", &format!("{doc}/content"), Body::empty());
        let response = server.clone().oneshot(request).await.unwrap();
        let refused = response.status().is_server_error();
        assert!(refused || response.into_body().collect().await.is_err());
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn reclassification_covers_every_version(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let doc = create(&server, json!({ "title": "plans" })).await;
    upload(&server, &doc, "", b"plaintext one").await;
    upload(&server, &doc, "", b"plaintext two").await;

    let (status, record) = send(
        &server,
        "PUT",
        &format!("{doc}/classification"),
        json!({ "to": "confidential" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{record}");
    assert_eq!(record["content"]["encrypted"], true);

    let stored = files(dir.path());
    assert_eq!(stored.len(), 2, "no plaintext copy is left behind");
    for file in stored {
        let bytes = std::fs::read(file).unwrap();
        assert!(!bytes.windows(9).any(|window| window == b"plaintext"));
    }
    let old = format!("{doc}/versions/1/content");
    assert_eq!(download(&server, &old).await, "plaintext one");
}

/// Destroying a document leaves nothing of it behind: no version, no
/// extracted text (#24) — only the evidence that it existed.
#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn deletion_takes_versions_and_text_along(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let doc = create(&server, json!({ "title": "obsolete" })).await;
    upload(&server, &doc, "", b"one").await;
    upload(&server, &doc, "", b"two").await;
    let text = format!("{doc}/text");
    let (status, _) = send(&server, "PUT", &text, json!({ "text": "one two" })).await;
    assert_eq!(status, StatusCode::OK);
    for to in ["in_use", "archived", "deletable"] {
        let uri = format!("{doc}/status");
        let (status, _) = send(&server, "POST", &uri, json!({ "to": to })).await;
        assert_eq!(status, StatusCode::OK);
    }

    let (status, certificate) = send(&server, "DELETE", &doc, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{certificate}");
    assert_eq!(certificate["versions"], 2);

    assert_eq!(get(&server, &text).await.0, StatusCode::NOT_FOUND);
    assert!(files(dir.path()).is_empty());
    for table in ["document_texts", "document_versions", "blobs", "documents"] {
        let query = sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}"));
        let left: i64 = sqlx::query_scalar(query).fetch_one(&pool).await.unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_failing_medium_blocks_the_certificate_until_it_works_again(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = server(&pool, dir.path()).await;
    let plan = json!([{ "retain_for_days": 0, "on_expiry": "auto_delete" }]);
    send(&server, "PUT", "/retention/plan", plan).await;
    let doc = create(&server, json!({ "title": "stubborn" })).await;
    upload(&server, &doc, "", b"bytes").await;
    for to in ["in_use", "archived"] {
        send(
            &server,
            "POST",
            &format!("{doc}/status"),
            json!({ "to": to }),
        )
        .await;
    }

    // Same database, but the medium holding the blob is not attached.
    let detached = common::serve(&pool, AppState::new(pool.clone())).await;
    let (_, outcome) = send(&detached, "POST", "/retention/sweep", Value::Null).await;
    assert_eq!(outcome["deleted"], json!([]));
    assert_eq!(get(&server, &doc).await.0, StatusCode::OK);

    let (_, outcome) = send(&server, "POST", "/retention/sweep", Value::Null).await;
    assert_eq!(outcome["deleted"].as_array().unwrap().len(), 1);
    assert!(files(dir.path()).is_empty());
}
