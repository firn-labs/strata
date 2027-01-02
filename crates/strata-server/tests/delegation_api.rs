//! The workflow engine acting on behalf of people, and the feed it reads
//! (WORKFLOW-08).

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{Server, filed};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::AppState;
use uuid::Uuid;

const TOKEN: &str = "a token only the two services know";

async fn server(pool: &PgPool) -> Server {
    let server = common::serve(pool, AppState::new(pool.clone())).await;
    server.state.set_workflow_token(Some(TOKEN)).await.unwrap();
    server
}

/// A request with the engine's token, for `person` if there is one.
async fn as_engine(
    server: &Server,
    person: Option<&str>,
    run: Option<&str>,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json");
    if let Some(person) = person {
        request = request.header("x-strata-on-behalf-of", person);
    }
    if let Some(run) = run {
        request = request.header("x-strata-run", run);
    }
    let request = request.body(Body::from(body.to_string())).unwrap();
    let (parts, body) = server.clone().oneshot(request).await.unwrap().into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (
        parts.status,
        serde_json::from_slice(&bytes).unwrap_or_default(),
    )
}

async fn create(server: &Server, user: &str, body: Value) -> String {
    let (status, document) = server.send(user, "POST", "/documents", body).await;
    assert_eq!(status, StatusCode::CREATED, "{document}");
    document["id"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_engine_has_exactly_the_rights_of_the_person(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server, "alice", filed(json!({ "title": "offer" }))).await;
    let uri = format!("/documents/{id}");

    // A draft is its owner's business: not the engine's own, nor Bob's.
    for person in [None, Some("bob"), Some("admin")] {
        let (status, _) = as_engine(&server, person, None, "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{person:?}");
    }
    let (status, _) = as_engine(&server, Some("alice"), None, "GET", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_audit_trail_names_the_person_and_the_engine(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server, "alice", filed(json!({ "title": "offer" }))).await;
    let run = Uuid::new_v4().to_string();

    let uri = format!("/documents/{id}");
    let change = json!({ "set_metadata": { "checked": "true" } });
    let (status, body) = as_engine(&server, Some("alice"), Some(&run), "PATCH", &uri, change).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, entries) = server
        .send("alice", "GET", &format!("{uri}/audit"), Value::Null)
        .await;
    let entries = entries.as_array().unwrap();
    // What people do themselves has no such mark.
    assert_eq!(entries[0]["action"], "document.created");
    assert_eq!(entries[0].get("via"), None);
    assert_eq!(entries[1]["action"], "document.updated");
    assert_eq!(entries[1]["actor"], "alice");
    assert_eq!(entries[1]["via"], "workflow");
    assert_eq!(entries[1]["run"], run);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn only_the_engine_acts_for_others_and_only_on_documents(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server, "alice", filed(json!({ "title": "offer" }))).await;

    // Not even an administrator can borrow somebody's rights.
    for user in ["bob", "admin"] {
        let token = common::account(&pool, user, &[]).await;
        let request = Request::get(format!("/documents/{id}"))
            .header("authorization", format!("Bearer {token}"))
            .header("x-strata-on-behalf-of", "alice")
            .body(Body::empty())
            .unwrap();
        let response = server.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{user}");
    }

    for (method, uri) in [
        ("GET", "/auth/me".to_owned()),
        ("GET", "/auth/tokens".to_owned()),
        ("POST", "/auth/logout".to_owned()),
        ("GET", "/users".to_owned()),
        ("PUT", format!("/documents/{id}/access")),
        ("DELETE", format!("/documents/{id}")),
        ("GET", format!("/documents/{id}/content")),
    ] {
        let (status, _) = as_engine(&server, Some("alice"), None, method, &uri, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_disabled_or_unknown_person_lends_no_rights(pool: PgPool) {
    let server = server(&pool).await;
    let id = create(&server, "alice", filed(json!({ "title": "offer" }))).await;
    sqlx::query("UPDATE users SET disabled = TRUE WHERE name = 'alice'")
        .execute(&pool)
        .await
        .unwrap();

    let uri = format!("/documents/{id}");
    for person in ["alice", "nobody", "workflow", ""] {
        let (status, body) = as_engine(&server, Some(person), None, "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{person}");
        assert_eq!(body["reason"], "person_unavailable", "{person}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn single_keys_of_the_metadata_can_be_set(pool: PgPool) {
    let server = server(&pool).await;
    let body = json!({ "title": "offer", "metadata": { "a": "1", "b": "2", "c": "3" } });
    let id = create(&server, "alice", filed(body)).await;
    let (status, document) = server
        .send(
            "alice",
            "PATCH",
            &format!("/documents/{id}"),
            json!({ "set_metadata": { "b": "20", "c": null, "missing": null, "d": "4" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{document}");
    assert_eq!(
        document["metadata"],
        json!({ "a": "1", "b": "20", "d": "4" })
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_feed_tells_what_was_filed_where_and_by_which_run(pool: PgPool) {
    let server = server(&pool).await;
    common::open_folder(&pool, "/done").await;
    let run = Uuid::new_v4().to_string();

    create(&server, "alice", json!({ "title": "not filed" })).await;
    let body = json!({ "title": "bill", "doc_type": "invoice" });
    let id = create(&server, "alice", filed(body)).await;
    let uri = format!("/documents/{id}");
    // Neither a new title nor the same folder counts as filing.
    let same = json!({ "title": "Bill", "folder": "/shared" });
    server.send("alice", "PATCH", &uri, same).await;
    let to = json!({ "folder": "/done" });
    as_engine(&server, Some("alice"), Some(&run), "PATCH", &uri, to).await;
    let to = json!({ "to": "in_use" });
    let (status, _) = server
        .send("alice", "POST", &format!("{uri}/status"), to)
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, feed) = as_engine(&server, None, None, "GET", "/events", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(feed["latest"], 3);
    let events = feed["events"].as_array().unwrap();
    assert_eq!(events.len(), 3, "{feed}");
    assert_eq!(events[0]["event"], "filed");
    assert_eq!(events[0]["document"], id);
    assert_eq!(events[0]["folder"], "/shared");
    assert_eq!(events[0]["doc_type"], "invoice");
    assert_eq!(events[0]["run"], Value::Null);
    assert_eq!(events[1]["event"], "filed");
    assert_eq!(events[1]["folder"], "/done");
    assert_eq!(events[1]["by"], "alice");
    assert_eq!(events[1]["run"], run);
    assert_eq!(events[2]["event"], "status_changed");
    assert_eq!(events[2]["to"], "in_use");

    let (_, feed) = as_engine(
        &server,
        None,
        None,
        "GET",
        "/events?after=1&limit=1",
        Value::Null,
    )
    .await;
    assert_eq!(feed["events"].as_array().unwrap().len(), 1);
    assert_eq!(feed["events"][0]["seq"], 2);
    assert_eq!(feed["latest"], 3);
    let (status, _) = server.send("alice", "GET", "/events", Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
