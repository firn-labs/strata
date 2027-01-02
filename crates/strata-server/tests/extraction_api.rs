//! End-to-end tests for reading the text of uploaded files (CAPTURE-07).
//! They need `pdftotext`, `pdftoppm`, and `tesseract`, like the server itself.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::body::Bytes;
use axum::http::{Request, StatusCode};
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::{
    AppState, OperatorKey, Recognizer, StorageBackend, Tesseract, extract_next, recognize_next,
};
use strata_storage::MemoryProvider;
use tokio::sync::Notify;

async fn server(pool: &PgPool) -> Server {
    common::serve(pool, state(pool)).await
}

fn state(pool: &PgPool) -> AppState {
    let backend = StorageBackend {
        name: "memory".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(MemoryProvider::default()),
    };
    AppState::with_storage(pool.clone(), vec![backend], OperatorKey::generate())
}

/// A server that recognizes text in images the way `recognizer` does.
async fn seeing(pool: &PgPool, recognizer: impl Recognizer + 'static) -> Server {
    common::serve(pool, state(pool).recognizer(Arc::new(recognizer))).await
}

/// Says the same about every image, and counts them.
struct Says(Result<&'static str, &'static str>, Arc<AtomicUsize>);

impl Says {
    fn new(answer: Result<&'static str, &'static str>) -> (Self, Arc<AtomicUsize>) {
        let seen = Arc::new(AtomicUsize::new(0));
        (Self(answer, seen.clone()), seen)
    }
}

#[async_trait::async_trait]
impl Recognizer for Says {
    async fn recognize(&self, image: Bytes) -> Result<String, String> {
        assert!(image.starts_with(b"P5") || image.starts_with(b"\x89PNG"));
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.map(str::to_owned).map_err(str::to_owned)
    }
}

/// A page that says `text`, without the parts readers can do without.
fn pdf(text: &str) -> Vec<u8> {
    page(&format!("BT /F 12 Tf 50 700 Td ({text}) Tj ET"))
}

/// A page with these drawing instructions.
fn page(content: &str) -> Vec<u8> {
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
    while extract_next(server.state.clone()).await.unwrap()
        || recognize_next(server.state.clone()).await.unwrap()
    {}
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

/// Two pages: one with text, and one with nothing but a gray box.
fn half_scanned() -> Vec<u8> {
    "%PDF-1.4\n\
     1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n\
     2 0 obj <</Type/Pages/Kids[3 0 R 6 0 R]/Count 2>> endobj\n\
     3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R\
     /Resources<</Font<</F 5 0 R>>>>>> endobj\n\
     4 0 obj <</Length 43>> stream\nBT /F 12 Tf 50 700 Td (Quarterly turbine) Tj ET\nendstream endobj\n\
     5 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica>> endobj\n\
     6 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 99999 99999]/Contents 7 0 R>> endobj\n\
     7 0 obj <</Length 27>> stream\n0.5 g 100 100 200 200 re f \nendstream endobj\n\
     trailer <</Root 1 0 R>>\n%%EOF\n"
        .into()
}

async fn text(server: &Server, id: &str) -> Value {
    let uri = format!("/documents/{id}/text");
    server.send("alice", "GET", &uri, Value::Null).await.1
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn only_pages_without_text_are_recognized(pool: PgPool) {
    let (recognizer, seen) = Says::new(Ok("Werkstatt"));
    let server = seeing(&pool, recognizer).await;
    let id = create(&server).await;
    upload(&server, &id, "application/pdf", pdf("Quarterly turbine")).await;
    extract_all(&server).await;
    assert_eq!(seen.load(Ordering::SeqCst), 0);
    assert_eq!(text(&server, &id).await["recognized"], false);

    upload(&server, &id, "application/pdf", half_scanned()).await;
    assert!(extract_next(server.state.clone()).await.unwrap());
    // What can be read at once can be found at once.
    assert_eq!(outcome(&server, &id).await, "pending");
    assert_eq!(hits(&server, "text=turbine").await, 1);
    extract_all(&server).await;
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    assert_eq!(outcome(&server, &id).await, "stored");
    let found = text(&server, &id).await;
    assert_eq!(found["text"], "Quarterly turbine\n\nWerkstatt");
    assert_eq!(found["recognized"], true);
    assert_eq!(found["extracted_by"], "text-extraction");
    assert_eq!(hits(&server, "text=werkstatt").await, 1);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_failed_recognition_keeps_the_text_there_was(pool: PgPool) {
    let (recognizer, _) = Says::new(Err("broken"));
    let server = seeing(&pool, recognizer).await;
    let (mixed, scan) = (create(&server).await, create(&server).await);
    upload(&server, &mixed, "application/pdf", half_scanned()).await;
    upload(
        &server,
        &scan,
        "application/pdf",
        page("0.5 g 9 9 9 9 re f"),
    )
    .await;
    extract_all(&server).await;
    assert_eq!(outcome(&server, &mixed).await, "stored");
    assert_eq!(hits(&server, "text=turbine").await, 1);
    assert_eq!(outcome(&server, &scan).await, "failed");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn text_supplied_during_recognition_stays(pool: PgPool) {
    struct Slow(Arc<Notify>, Arc<Notify>);
    #[async_trait::async_trait]
    impl Recognizer for Slow {
        async fn recognize(&self, _: Bytes) -> Result<String, String> {
            self.0.notify_one();
            self.1.notified().await;
            Ok("wrongly recognized".into())
        }
    }
    let (started, go_on) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let server = seeing(&pool, Slow(started.clone(), go_on.clone())).await;
    let id = create(&server).await;
    upload(&server, &id, "application/pdf", half_scanned()).await;
    assert!(extract_next(server.state.clone()).await.unwrap());
    let work = tokio::spawn(recognize_next(server.state.clone()));
    started.notified().await;
    let uri = format!("/documents/{id}/text");
    let body = json!({ "text": "by hand" });
    server.send("alice", "PUT", &uri, body).await;
    go_on.notify_one();
    work.await.unwrap().unwrap();
    extract_all(&server).await;
    let found = text(&server, &id).await;
    assert_eq!(found["text"], "by hand");
    assert_eq!(found["extracted_by"], "alice");
    assert_eq!(found["recognized"], false);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn images_are_recognized_unless_they_are_dangerous(pool: PgPool) {
    let (recognizer, seen) = Says::new(Ok("Kassenbon"));
    let server = seeing(&pool, recognizer).await;
    let png = |side: u32| {
        let mut image = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        image.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
        image.extend([8, 0, 0, 0, 0, 0, 0, 0, 0]);
        image
    };
    let (small, bomb) = (create(&server).await, create(&server).await);
    upload(&server, &small, "image/png", png(100)).await;
    upload(&server, &bomb, "image/png", png(60_000)).await;
    extract_all(&server).await;
    assert_eq!(outcome(&server, &small).await, "stored");
    assert_eq!(outcome(&server, &bomb).await, "failed");
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

/// The real thing: words drawn as an image, in both languages.
#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn tesseract_reads_german_and_english(pool: PgPool) {
    let tesseract = Tesseract::find("deu+eng").await.unwrap();
    assert!(Tesseract::find("deu+klingon").await.is_err());
    let server = seeing(&pool, tesseract).await;
    // Text that is drawn as an outline is no text to `pdftotext`… but this
    // one is: so print the page first, and file the picture.
    let drawn = {
        use std::io::Write;
        let mut child = std::process::Command::new("pdftoppm")
            .args(["-png", "-r", "300", "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let content = "BT /F 24 Tf 50 700 Td (Rechnung for the workshop) Tj ET";
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&page(content))
            .unwrap();
        child.wait_with_output().unwrap().stdout
    };
    let id = create(&server).await;
    upload(&server, &id, "image/png", drawn).await;
    extract_all(&server).await;
    assert_eq!(outcome(&server, &id).await, "stored");
    assert_eq!(hits(&server, "text=rechnung").await, 1);
    assert_eq!(hits(&server, "text=workshop").await, 1);
}
