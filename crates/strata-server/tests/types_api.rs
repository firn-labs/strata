//! End-to-end tests for document types (CAPTURE-10) and the filing rules
//! they set (STORE-13).

mod common;

use axum::http::StatusCode;
use common::{SHARED, Server};
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::AppState;

async fn server(pool: &PgPool) -> Server {
    common::serve(pool, AppState::new(pool.clone())).await
}

fn bill() -> Value {
    json!({ "name": "Bill", "fields": [
        { "key": "number", "label": "Number", "kind": "text", "required": true },
        { "key": "amount", "label": "Amount", "kind": "number", "required": true },
        { "key": "due", "label": "Due", "kind": "date", "required": false },
        { "key": "currency", "label": "Currency", "kind": "choice", "required": false,
          "options": ["EUR", "CHF"] },
    ] })
}

async fn define(server: &Server, definition: Value) {
    let (status, body) = server
        .send("admin", "POST", "/document-types", definition)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

async fn folder_id(server: &Server, path: &str) -> String {
    let (_, folders) = server.send("admin", "GET", "/folders", Value::Null).await;
    let folder = folders
        .as_array()
        .unwrap()
        .iter()
        .find(|folder| folder["path"] == path)
        .unwrap();
    folder["id"].as_str().unwrap().to_owned()
}

async fn accept(server: &Server, path: &str, types: Value) {
    let id = folder_id(server, path).await;
    let uri = format!("/folders/{id}/doc-types");
    let (status, body) = server.send("admin", "PUT", &uri, types).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn create(server: &Server, body: Value) -> (StatusCode, Value) {
    server.send("alice", "POST", "/documents", body).await
}

async fn patch(server: &Server, id: &Value, body: Value) -> (StatusCode, Value) {
    let uri = format!("/documents/{}", id.as_str().unwrap());
    server.send("alice", "PATCH", &uri, body).await
}

const REFUSED: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn filing_asks_for_what_the_type_requires(pool: PgPool) {
    let server = server(&pool).await;
    define(&server, bill()).await;

    let (status, body) = create(
        &server,
        json!({ "title": "Power", "folder": SHARED, "doc_type": "Bill",
                "metadata": { "amount": "12,50", "number": " " } }),
    )
    .await;
    assert_eq!(status, REFUSED);
    assert_eq!(
        body["fields"],
        json!({ "number": "missing", "amount": "invalid" })
    );

    let (status, doc) = create(
        &server,
        json!({ "title": "Power", "folder": SHARED, "doc_type": "Bill",
                "metadata": { "amount": " 12.50", "number": "A-1", "free": "text" } }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let expected = json!({ "amount": "12.50", "number": "A-1", "free": "text" });
    assert_eq!(doc["metadata"], expected);

    // There is no way around it by changing the document afterwards.
    let (status, _) = patch(&server, &doc["id"], json!({ "metadata": {} })).await;
    assert_eq!(status, REFUSED);
    let (status, _) = create(&server, json!({ "title": "x", "doc_type": "Bil" })).await;
    assert_eq!(status, REFUSED);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn an_unfiled_draft_may_be_incomplete_until_it_is_filed_or_used(pool: PgPool) {
    let server = server(&pool).await;
    define(&server, bill()).await;
    let body = json!({ "title": "Inbox", "doc_type": "Bill" });
    let (status, doc) = create(&server, body).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = patch(&server, &doc["id"], json!({ "folder": SHARED })).await;
    assert_eq!(status, REFUSED);
    assert_eq!(body["fields"]["number"], "missing");
    let uri = format!("/documents/{}/status", doc["id"].as_str().unwrap());
    let to = json!({ "to": "in_use" });
    let (status, _) = server.send("alice", "POST", &uri, to.clone()).await;
    assert_eq!(status, REFUSED);

    let complete = json!({ "folder": SHARED, "metadata": { "number": "1", "amount": "2" } });
    assert_eq!(patch(&server, &doc["id"], complete).await.0, StatusCode::OK);
    let (status, _) = server.send("alice", "POST", &uri, to).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_folder_decides_which_types_it_takes(pool: PgPool) {
    common::open_folder(&pool, "/finance/bills/2026").await;
    common::open_folder(&pool, "/finance/misc").await;
    let server = server(&pool).await;
    accept(&server, "/finance", json!(["invoice", "contract"])).await;
    accept(&server, "/finance/misc", json!([])).await;

    let file = |folder: &str, doc_type: Value| {
        let body = json!({ "title": "x", "folder": folder, "doc_type": doc_type });
        let server = server.clone();
        async move { create(&server, body).await }
    };
    let deep = "/finance/bills/2026";
    assert_eq!(file(deep, json!("invoice")).await.0, StatusCode::CREATED);
    let (status, body) = file(deep, Value::Null).await;
    assert_eq!(status, REFUSED);
    assert_eq!(body["doc_types"], json!(["invoice", "contract"]));
    assert_eq!(file(deep, json!("note")).await.0, REFUSED);
    let misc = "/finance/misc";
    assert_eq!(file(misc, Value::Null).await.0, StatusCode::CREATED);

    // Refiling is filing, too.
    let (_, note) = file(SHARED, json!("note")).await;
    let (status, _) = patch(&server, &note["id"], json!({ "folder": deep })).await;
    assert_eq!(status, REFUSED);

    let (_, folders) = server.send("alice", "GET", "/folders", Value::Null).await;
    let types = |path: &str| {
        let folders = folders.as_array().unwrap();
        folders.iter().find(|f| f["path"] == path).unwrap()["doc_types"].clone()
    };
    assert_eq!(types(deep), json!(["invoice", "contract"]));
    assert_eq!(types(misc), json!([]));

    // Only those who manage the folder decide, and only on existing types.
    let uri = format!("/folders/{}/doc-types", folder_id(&server, misc).await);
    let (status, _) = server.send("alice", "PUT", &uri, json!(["note"])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.send("admin", "PUT", &uri, json!(["nope"])).await;
    assert_eq!(status, REFUSED);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn new_rules_leave_existing_documents_editable(pool: PgPool) {
    let server = server(&pool).await;
    let body = json!({ "title": "Old", "folder": SHARED, "doc_type": "note" });
    let (_, doc) = create(&server, body).await;
    let rule = json!({ "name": "note", "fields": [
        { "key": "topic", "label": "Topic", "kind": "text", "required": true }
    ] });
    let (status, _) = server
        .send("admin", "PUT", "/document-types/note", rule)
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = patch(&server, &doc["id"], json!({ "title": "Newer" })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = patch(&server, &doc["id"], json!({ "metadata": { "a": "b" } })).await;
    assert_eq!(status, REFUSED);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn renaming_a_type_reaches_everything_that_mentions_it(pool: PgPool) {
    let server = server(&pool).await;
    accept(&server, SHARED, json!(["invoice"])).await;
    let body = json!({ "title": "x", "folder": SHARED, "doc_type": "invoice" });
    let (_, doc) = create(&server, body).await;
    let plan = |name: &str| json!([{ "doc_type": name, "retain_for_days": 1, "on_expiry": "auto_delete" }]);
    let (status, _) = server
        .send("admin", "PUT", "/retention/plan", plan("invoice"))
        .await;
    assert_eq!(status, StatusCode::OK);

    // Refused while in use, by whatever uses it.
    let uri = "/document-types/invoice";
    let (status, _) = server.send("admin", "DELETE", uri, Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let renamed = json!({ "name": "Rechnung / Beleg", "fields": [] });
    let (status, _) = server.send("admin", "PUT", uri, renamed).await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/documents/{}", doc["id"].as_str().unwrap());
    let (_, doc) = server.send("alice", "GET", &path, Value::Null).await;
    assert_eq!(doc["doc_type"], "Rechnung / Beleg");
    let (_, now) = server
        .send("admin", "GET", "/retention/plan", Value::Null)
        .await;
    assert_eq!(now, plan("Rechnung / Beleg"));
    let (_, found) = server
        .send("alice", "GET", "/search?text=beleg", Value::Null)
        .await;
    assert_eq!(found["total"], 1);

    // The name can hold characters that mean something in an address.
    let uri = "/document-types/Rechnung%20%2F%20Beleg";
    let same = json!({ "name": "Rechnung / Beleg", "fields": [] });
    assert_eq!(
        server.send("admin", "PUT", uri, same).await.0,
        StatusCode::OK
    );
    let (status, _) = server
        .send(
            "admin",
            "PUT",
            "/document-types/invoice",
            json!({ "name": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn types_are_defined_by_administrators_and_read_by_everyone(pool: PgPool) {
    let server = server(&pool).await;
    let (status, _) = server
        .send("alice", "POST", "/document-types", bill())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    define(&server, bill()).await;
    let again = json!({ "name": "BILL", "fields": [] });
    let (status, _) = server.send("admin", "POST", "/document-types", again).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let bad = json!({ "name": "x", "fields": [{ "key": "A b", "label": "x" }] });
    let (status, _) = server.send("admin", "POST", "/document-types", bad).await;
    assert_eq!(status, REFUSED);

    let (_, types) = server
        .send("alice", "GET", "/document-types", Value::Null)
        .await;
    assert_eq!(types[0], bill());
    let (status, _) = server
        .send("admin", "DELETE", "/document-types/Bill", Value::Null)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
