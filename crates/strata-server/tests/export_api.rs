//! Exports: everything for the operator, a folder for those who may see it
//! (STORE-06), and the page for operations.

mod common;

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::Server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::{AppState, MIGRATOR, OperatorKey, SCHEMA, StorageBackend, export};
use strata_storage::LocalFsProvider;

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn state(pool: &PgPool, root: &Path) -> AppState {
    let backend = StorageBackend {
        name: "local".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(LocalFsProvider::new(root)),
    };
    let key = OperatorKey::from_hex(KEY).unwrap();
    AppState::with_storage(pool.clone(), vec![backend], key)
}

/// The test's own database, with the tables where the real one has them.
async fn installed(pool: PgPool) -> PgPool {
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut url = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    url.set_path(&name);
    strata_db::connect(url.as_str(), SCHEMA, &MIGRATOR)
        .await
        .unwrap()
}

async fn ok(server: &Server, user: &str, method: &str, uri: &str, body: Value) -> Value {
    let (status, answer) = server.send(user, method, uri, body).await;
    assert!(status.is_success(), "{method} {uri}: {status} {answer}");
    answer
}

async fn document(server: &Server, body: Value, texts: &[&str]) -> String {
    let document = ok(server, "alice", "POST", "/documents", body).await;
    let id = document["id"].as_str().unwrap().to_owned();
    for text in texts {
        let request = Request::put(format!("/documents/{id}/content"))
            .header(common::USER, "alice")
            .header("content-type", "text/plain")
            .body(Body::from((*text).to_owned()))
            .unwrap();
        let response = server.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    id
}

async fn publish(server: &Server, id: &str) {
    let uri = format!("/documents/{id}/status");
    ok(server, "alice", "POST", &uri, json!({ "to": "in_use" })).await;
}

fn unpack(bytes: Vec<u8>) -> BTreeMap<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|n| {
            let mut file = archive.by_index(n).unwrap();
            let name = file.name().unwrap().into_owned();
            // Nothing leads out of where it is unpacked.
            assert!(file.enclosed_name().is_some(), "{name}");
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (name, text)
        })
        .collect()
}

async fn download(server: &Server, user: &str, folder: &str) -> Result<Vec<u8>, StatusCode> {
    let request = Request::get(format!("/folders/{folder}/export"))
        .header(common::USER, user)
        .body(Body::empty())
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    if !response.status().is_success() {
        return Err(response.status());
    }
    Ok(response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec())
}

fn parsed(files: &BTreeMap<String, String>, name: &str) -> Value {
    let text = files.get(name).unwrap_or_else(|| panic!("no {name}"));
    serde_json::from_str(text).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_operator_gets_everything_but_secrets(pool: PgPool) {
    let pool = installed(pool).await;
    let dir = tempfile::tempdir().unwrap();
    let server = common::serve(&pool, state(&pool, &dir.path().join("blobs"))).await;
    common::open_folder(&pool, "/Contracts/2027").await;
    let filed = json!({ "title": "../Rent: office", "folder": "/Contracts/2027",
        "keywords": ["office"], "metadata": { "partner": "Example Ltd" } });
    let rent = document(&server, filed, &["first", "second"]).await;
    let twin = json!({ "title": "../rent? office", "folder": "/Contracts/2027",
        "classification": "strictly_confidential" });
    document(&server, twin, &["hush"]).await;
    document(&server, json!({ "title": "Draft" }), &["draft"]).await;
    let text = json!({ "text": "the words in it" });
    ok(
        &server,
        "alice",
        "PUT",
        &format!("/documents/{rent}/text"),
        text,
    )
    .await;
    let connection = json!({ "url": "https://hooks.example.org/in/s3cret-path",
        "private_network": false, "access": [], "secrets": { "Authorization": "s3cret-header" } });
    ok(&server, "admin", "PUT", "/connections/chat", connection).await;
    sqlx::query("UPDATE users SET password_hash = 's3cret-hash' WHERE name = 'bob'")
        .execute(&pool)
        .await
        .unwrap();

    let operator = state(&pool, &dir.path().join("blobs"));
    let (path, summary) = export::complete(&operator, dir.path()).await.unwrap();
    assert_eq!(summary.documents, 3);
    assert_eq!(summary.problems, [""; 0]);
    let files = unpack(std::fs::read(&path).unwrap());

    let first = "documents/Contracts/2027/_Rent_ office";
    assert_eq!(files[&format!("{first}/v1.txt")], "first");
    assert_eq!(files[&format!("{first}/v2.txt")], "second");
    assert_eq!(files[&format!("{first}/text.txt")], "the words in it");
    let record = parsed(&files, &format!("{first}/document.json"));
    assert_eq!(record["title"], "../Rent: office");
    assert_eq!(record["metadata"]["partner"], "Example Ltd");
    assert_eq!(record["versions"][1]["file"], "v2.txt");
    assert_eq!(record["versions"][1]["created_by"], "alice");
    let second = "documents/Contracts/2027/_rent_ office (2)";
    assert_eq!(files[&format!("{second}/v1.txt")], "hush");
    assert_eq!(files["unfiled/Draft/v1.txt"], "draft");
    assert_eq!(
        parsed(&files, "documents.json").as_array().unwrap().len(),
        3
    );
    assert_eq!(parsed(&files, "export.json")["documents"], 3);
    assert!(parsed(&files, "policies.json")["status"].is_object());
    assert_eq!(
        parsed(&files, "connections.json")[0]["host"],
        "hooks.example.org"
    );
    let trail = &files["audit.jsonl"];
    assert!(trail.lines().count() > 5 && trail.contains("connection.set"));

    for (name, text) in &files {
        assert!(!text.contains("s3cret"), "a secret in {name}");
        assert!(!text.contains("token of"), "a token in {name}");
        assert!(!text.contains(KEY), "the key in {name}");
    }
    let (_, trail) = server
        .send("admin", "GET", "/audit?action=export.created", Value::Null)
        .await;
    assert_eq!(trail[0]["details"]["documents"], 3);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_folder_is_exported_as_its_reader_sees_it(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = common::serve(&pool, state(&pool, dir.path())).await;
    let folder = |path: &str, access: Value| json!({ "path": path, "access": access });
    let team = json!({ "view": [{ "user": "bob" }], "edit": [{ "user": "alice" }] });
    let only_alice = json!({ "edit": [{ "user": "alice" }] });
    let sales = ok(&server, "admin", "POST", "/folders", folder("/Sales", team)).await;
    let sales = sales["id"].as_str().unwrap();
    let secret = folder("/Sales/Secret plans", only_alice);
    ok(&server, "admin", "POST", "/folders", secret).await;
    let offer = json!({ "title": "Offer", "folder": "/Sales" });
    let offer = document(&server, offer, &["an offer"]).await;
    let plan = json!({ "title": "Takeover", "folder": "/Sales/Secret plans" });
    document(&server, plan, &["a plan"]).await;

    // Others do not see drafts.
    publish(&server, &offer).await;

    let bobs = unpack(download(&server, "bob", sales).await.unwrap());
    assert_eq!(bobs["documents/Sales/Offer/v1.txt"], "an offer");
    assert_eq!(parsed(&bobs, "export.json")["folder"], "/Sales");
    for (name, text) in &bobs {
        let all = format!("{name} {text}");
        assert!(!all.contains("Secret plans") && !all.contains("Takeover"));
    }
    assert!(!bobs.contains_key("users.json") && !bobs.contains_key("audit.jsonl"));
    let alices = unpack(download(&server, "alice", sales).await.unwrap());
    assert_eq!(
        alices["documents/Sales/Secret plans/Takeover/v1.txt"],
        "a plan"
    );
    // No access: no such folder. Administrators get what they may view.
    assert_eq!(
        download(&server, "carol", sales).await.unwrap_err(),
        StatusCode::NOT_FOUND
    );
    let admins = unpack(download(&server, "admin", sales).await.unwrap());
    assert_eq!(parsed(&admins, "export.json")["documents"], 0);

    let trail = ok(
        &server,
        "admin",
        "GET",
        "/audit?action=content.read&actor=bob",
        Value::Null,
    )
    .await;
    assert_eq!(trail[0]["subject"], offer);
    assert_eq!(trail[0]["details"]["export"], sales);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn what_cannot_be_read_is_named(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = common::serve(&pool, state(&pool, dir.path())).await;
    let folder = json!({ "path": "/Sales", "access": { "edit": [{ "user": "alice" }] } });
    let folder = ok(&server, "admin", "POST", "/folders", folder).await;
    let offer = json!({ "title": "Offer", "folder": "/Sales" });
    document(&server, offer, &["an offer"]).await;
    let id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM blobs")
        .fetch_one(&pool)
        .await
        .unwrap();
    let id = id.to_string();
    std::fs::write(dir.path().join(&id[..2]).join(&id), "AN OFFER").unwrap();

    let export = download(&server, "alice", folder["id"].as_str().unwrap()).await;
    let files = unpack(export.unwrap());
    assert!(files["PROBLEMS.txt"].contains("documents/Sales/Offer: version 1"));
    assert!(!files.contains_key("documents/Sales/Offer/v1.txt"));
    let record = parsed(&files, "documents/Sales/Offer/document.json");
    assert_eq!(record["versions"][0]["file"], Value::Null);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn administrators_see_how_things_are(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let server = common::serve(&pool, state(&pool, dir.path())).await;
    let mine = document(&server, json!({ "title": "Private" }), &["text"]).await;
    let open = common::filed(json!({ "title": "Shared" }));
    let shared = document(&server, open, &["text"]).await;
    publish(&server, &shared).await;
    for (id, outcome) in [(&mine, "failed"), (&shared, "failed")] {
        sqlx::query(
            "INSERT INTO text_extractions (document, version, outcome, attempts, at)
             VALUES ($1::uuid, 1, $2, 3, now())",
        )
        .bind(id)
        .bind(outcome)
        .execute(&pool)
        .await
        .unwrap();
    }

    for uri in ["/operations", "/operations/texts"] {
        let (status, _) = server.send("alice", "GET", uri, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let state = ok(&server, "admin", "GET", "/operations", Value::Null).await;
    assert_eq!(state["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(state["documents"], 2);
    assert_eq!(state["storage"][0]["files"], 2);
    assert_eq!(state["storage"][0]["bytes"], 8);
    assert!(state["storage"][0]["free"].as_u64() > Some(0));
    assert_eq!(state["texts"]["failed"], 2);
    assert_eq!(state["backups"], Value::Null);

    // Being an administrator opens no document.
    let listed = ok(&server, "admin", "GET", "/operations/texts", Value::Null).await;
    assert_eq!(listed["documents"][0]["title"], "Shared");
    assert_eq!(listed["documents"].as_array().unwrap().len(), 1);
    assert_eq!(listed["others"], 1);
    assert!(!listed.to_string().contains("Private"));

    let uri = "/operations/texts/retry";
    let retried = ok(&server, "admin", "POST", uri, Value::Null).await;
    assert_eq!(retried["retried"], 2);
    let state = ok(&server, "admin", "GET", "/operations", Value::Null).await;
    assert_eq!(state["texts"]["waiting"], 2);
}
