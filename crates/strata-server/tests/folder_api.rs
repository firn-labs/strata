//! End-to-end tests for folders and access lists (ACCESS-09).

mod common;

use axum::http::StatusCode;
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::AppState;

async fn server(pool: &PgPool) -> Server {
    common::serve(pool, AppState::new(pool.clone())).await
}

/// Create a folder as the administrator; returns `/folders/{id}`.
async fn folder(server: &Server, path: &str, access: Value) -> String {
    let body = json!({ "path": path, "access": access });
    let (status, folder) = server.send("admin", "POST", "/folders", body).await;
    assert_eq!(status, StatusCode::CREATED, "{folder}");
    format!("/folders/{}", folder["id"].as_str().unwrap())
}

/// File a document and put it in use; returns `/documents/{id}`.
async fn document(server: &Server, user: &str, body: Value) -> String {
    let (status, doc) = server.send(user, "POST", "/documents", body).await;
    assert_eq!(status, StatusCode::CREATED, "{doc}");
    let uri = format!("/documents/{}", doc["id"].as_str().unwrap());
    let to = json!({ "to": "in_use" });
    server
        .send(user, "POST", &format!("{uri}/status"), to)
        .await;
    uri
}

async fn get(server: &Server, user: &str, uri: &str) -> StatusCode {
    server.send(user, "GET", uri, Value::Null).await.0
}

async fn patch(server: &Server, user: &str, uri: &str, body: Value) -> StatusCode {
    server.send(user, "PATCH", uri, body).await.0
}

async fn paths(server: &Server, user: &str) -> Vec<(String, Value)> {
    let (_, folders) = server.send(user, "GET", "/folders", Value::Null).await;
    folders
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["path"].as_str().unwrap().to_owned(), f["level"].clone()))
        .filter(|(path, _)| path != common::SHARED)
        .collect()
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn two_teams_share_an_installation_without_seeing_each_other(pool: PgPool) {
    let server = server(&pool).await;
    folder(&server, "/sales", json!({ "edit": [{ "user": "alice" }] })).await;
    folder(&server, "/legal", json!({ "edit": [{ "user": "bob" }] })).await;
    let body = json!({ "title": "Offer", "folder": "/sales" });
    let offer = document(&server, "alice", body).await;
    let text = json!({ "text": "discount" });
    server
        .send("alice", "PUT", &format!("{offer}/text"), text)
        .await;

    assert_eq!(get(&server, "alice", &offer).await, StatusCode::OK);
    for user in ["bob", "admin"] {
        for part in ["", "/content", "/text", "/versions", "/audit"] {
            let uri = format!("{offer}{part}");
            assert_eq!(get(&server, user, &uri).await, StatusCode::NOT_FOUND);
        }
        for (uri, empty) in [
            ("/documents", json!([])),
            ("/search?text=discount", json!({ "total": 0, "hits": [] })),
            ("/search/timeline", json!([])),
        ] {
            assert_eq!(server.send(user, "GET", uri, Value::Null).await.1, empty);
        }
    }
    assert_eq!(
        paths(&server, "bob").await,
        [("/legal".into(), json!("edit"))]
    );

    // Bob can neither file into the other folder nor learn that it exists.
    for path in ["/sales", "/nowhere"] {
        let body = json!({ "title": "Hello", "folder": path });
        let (status, answer) = server.send("bob", "POST", "/documents", body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            answer["error"],
            format!("folder {path} was not found").as_str()
        );
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn unfiled_documents_belong_to_their_owner_until_shared(pool: PgPool) {
    let server = server(&pool).await;
    let doc = document(&server, "alice", json!({ "title": "Notes" })).await;
    let access = format!("{doc}/access");
    assert_eq!(get(&server, "bob", &doc).await, StatusCode::NOT_FOUND);

    let list = json!({ "view": [{ "user": "bob" }] });
    let (status, _) = server.send("bob", "PUT", &access, list.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.send("alice", "PUT", &access, list).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(get(&server, "bob", &doc).await, StatusCode::OK);
    let rename = || json!({ "title": "Mine" });
    assert_eq!(
        patch(&server, "bob", &doc, rename()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        patch(&server, "alice", &doc, rename()).await,
        StatusCode::OK
    );
    assert_eq!(get(&server, "carol", &doc).await, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_nearest_access_list_decides(pool: PgPool) {
    let server = server(&pool).await;
    folder(&server, "/hr", json!({ "edit": ["anyone"] })).await;
    folder(&server, "/hr/2026", Value::Null).await;
    let private = json!({ "manage": [{ "user": "alice" }], "view": [{ "user": "carol" }] });
    let salaries = folder(&server, "/hr/salaries", private).await;

    let open = document(
        &server,
        "alice",
        json!({ "title": "Handbook", "folder": "/hr/2026" }),
    )
    .await;
    let closed = document(
        &server,
        "alice",
        json!({ "title": "Table", "folder": "/hr/salaries" }),
    )
    .await;
    assert_eq!(get(&server, "bob", &open).await, StatusCode::OK);
    assert_eq!(get(&server, "bob", &closed).await, StatusCode::NOT_FOUND);
    assert_eq!(get(&server, "carol", &closed).await, StatusCode::OK);

    // One document may deviate, in both directions.
    let list = json!({ "view": [{ "user": "bob" }] });
    let uri = format!("{closed}/access");
    server.send("alice", "PUT", &uri, list).await;
    assert_eq!(get(&server, "bob", &closed).await, StatusCode::OK);
    assert_eq!(get(&server, "carol", &closed).await, StatusCode::NOT_FOUND);

    // Back to the rules of the folder above.
    let uri = format!("{salaries}/access");
    server.send("alice", "PUT", &uri, Value::Null).await;
    let other = json!({ "title": "Plan", "folder": "/hr/salaries" });
    let other = document(&server, "bob", other).await;
    assert_eq!(get(&server, "carol", &other).await, StatusCode::OK);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_status_only_narrows_what_the_folder_grants(pool: PgPool) {
    let server = server(&pool).await;
    let list = json!({ "view": [{ "user": "carol" }], "edit": [{ "user": "alice" }],
                       "manage": [{ "user": "bob" }] });
    folder(&server, "/team", list).await;
    let body = json!({ "title": "Contract", "folder": "/team" });
    let (_, draft) = server.send("alice", "POST", "/documents", body).await;
    let doc = format!("/documents/{}", draft["id"].as_str().unwrap());
    assert_eq!(
        get(&server, "bob", &doc).await,
        StatusCode::NOT_FOUND,
        "a draft is its owner's, even for the folder's manager"
    );

    let status = format!("{doc}/status");
    let to = |to: &str| json!({ "to": to });
    server.send("alice", "POST", &status, to("in_use")).await;
    assert_eq!(
        patch(&server, "carol", &doc, json!({ "title": "x" })).await,
        StatusCode::FORBIDDEN,
        "the policy lets anyone edit, the folder does not"
    );
    let (code, _) = server.send("carol", "POST", &status, to("archived")).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = server.send("bob", "POST", &status, to("archived")).await;
    assert_eq!(code, StatusCode::OK, "managers are in charge");
    assert_eq!(
        patch(&server, "bob", &doc, json!({ "title": "x" })).await,
        StatusCode::FORBIDDEN,
        "but nobody edits an archived document"
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn refiling_needs_rights_on_both_sides_and_drops_exceptions(pool: PgPool) {
    let server = server(&pool).await;
    let both = json!([{ "user": "alice" }, { "user": "bob" }]);
    folder(&server, "/from", json!({ "edit": both })).await;
    folder(&server, "/to", json!({ "edit": both })).await;
    folder(&server, "/readonly", json!({ "view": both })).await;
    let doc = document(
        &server,
        "alice",
        json!({ "title": "File", "folder": "/from" }),
    )
    .await;
    let list = json!({ "edit": both, "view": [{ "user": "carol" }] });
    let uri = format!("{doc}/access");
    let (status, _) = server.send("admin", "PUT", &uri, list).await;
    assert_eq!(status, StatusCode::OK);

    let to = |folder: &str| json!({ "folder": folder });
    assert_eq!(
        patch(&server, "bob", &doc, to("/to")).await,
        StatusCode::FORBIDDEN,
        "bob may edit it, but is not in charge"
    );
    assert_eq!(
        patch(&server, "alice", &doc, to("/readonly")).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(get(&server, "carol", &doc).await, StatusCode::OK);
    assert_eq!(
        patch(&server, "alice", &doc, to("/to")).await,
        StatusCode::OK
    );
    assert_eq!(get(&server, "carol", &doc).await, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn managers_run_their_folder_themselves(pool: PgPool) {
    let server = server(&pool).await;
    let list = json!({ "manage": [{ "user": "alice" }], "edit": [{ "user": "bob" }] });
    let team = folder(&server, "/team", list).await;

    // Bob may add subfolders, but not decide who has access.
    let plain = json!({ "path": "/team/plans" });
    let (status, plans) = server.send("bob", "POST", "/folders", plain).await;
    assert_eq!(status, StatusCode::CREATED);
    let own = json!({ "path": "/team/mine", "access": { "manage": [{ "user": "bob" }] } });
    let (status, _) = server.send("bob", "POST", "/folders", own.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(get(&server, "bob", &team).await, StatusCode::FORBIDDEN);
    assert_eq!(get(&server, "carol", &team).await, StatusCode::NOT_FOUND);
    let (status, _) = server.send("alice", "POST", "/folders", own).await;
    assert_eq!(status, StatusCode::CREATED);

    // Alice loses sight of /team/mine, bob still sees the way there.
    let list = json!({ "manage": [{ "user": "alice" }] });
    let uri = format!("{team}/access");
    let (status, _) = server.send("alice", "PUT", &uri, list).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        paths(&server, "bob").await,
        [
            ("/team".into(), Value::Null),
            ("/team/mine".into(), json!("manage"))
        ]
    );
    let plans = format!("/folders/{}", plans["id"].as_str().unwrap());
    assert_eq!(get(&server, "bob", &plans).await, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn access_lists_only_name_what_exists(pool: PgPool) {
    let server = server(&pool).await;
    for trustee in [
        json!({ "user": "alcie" }),
        json!({ "group": "nobody" }),
        json!("owner"),
    ] {
        let body = json!({ "path": "/x", "access": { "view": [trustee] } });
        let (status, _) = server.send("admin", "POST", "/folders", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{trustee}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn moving_a_folder_takes_everything_along(pool: PgPool) {
    let server = server(&pool).await;
    let list = json!({ "manage": [{ "user": "alice" }] });
    let a = folder(&server, "/a", list.clone()).await;
    folder(&server, "/a/b", Value::Null).await;
    folder(&server, "/a/b/c", Value::Null).await;
    folder(&server, "/ab", list.clone()).await;
    folder(&server, "/z", list).await;
    let body = json!({ "title": "Deep", "folder": "/a/b/c" });
    let doc = document(&server, "alice", body).await;

    let to = |path: &str| json!({ "path": path });
    assert_eq!(
        patch(&server, "alice", &a, to("/a/b/a")).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        patch(&server, "alice", &a, to("/z")).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        patch(&server, "alice", &a, to("/z/a2")).await,
        StatusCode::OK
    );
    let moved: Vec<String> = paths(&server, "alice")
        .await
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(moved, ["/ab", "/z", "/z/a2", "/z/a2/b", "/z/a2/b/c"]);
    let (_, record) = server.send("alice", "GET", &doc, Value::Null).await;
    assert_eq!(record["folder"], "/z/a2/b/c");
    let parents: Vec<Option<String>> =
        sqlx::query_scalar("SELECT parent FROM folders WHERE path LIKE '/z/%' ORDER BY path")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        parents,
        [
            Some("/z".into()),
            Some("/z/a2".into()),
            Some("/z/a2/b".into())
        ]
    );

    assert_eq!(
        server.send("alice", "DELETE", &a, Value::Null).await.0,
        StatusCode::CONFLICT,
        "not empty"
    );
    // Back to the top level is not alice's to decide.
    assert_eq!(
        patch(&server, "alice", &a, to("/a")).await,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn administrators_can_hand_over_the_drafts_of_others(pool: PgPool) {
    let server = server(&pool).await;
    let body = json!({ "title": "Unfinished" });
    let (_, doc) = server.send("alice", "POST", "/documents", body).await;
    let doc = format!("/documents/{}", doc["id"].as_str().unwrap());
    let uri = format!("{doc}/owner");
    let to = |owner: &str| json!({ "owner": owner });
    for (user, owner, expected) in [
        ("alice", "bob", StatusCode::FORBIDDEN),
        ("admin", "nobody", StatusCode::UNPROCESSABLE_ENTITY),
        ("admin", "bob", StatusCode::NO_CONTENT),
    ] {
        assert_eq!(server.send(user, "PUT", &uri, to(owner)).await.0, expected);
    }
    assert_eq!(get(&server, "bob", &doc).await, StatusCode::OK);
    assert_eq!(get(&server, "alice", &doc).await, StatusCode::NOT_FOUND);

    // The administrator sees what happened, though not the document.
    let uri = "/audit?action=document.owner_set";
    let (_, trail) = server.send("admin", "GET", uri, Value::Null).await;
    assert_eq!(trail[0]["details"], json!({ "from": "alice", "to": "bob" }));
    assert!(doc.ends_with(trail[0]["subject"].as_str().unwrap()));
}

/// Folders were plain text on documents before 0.3.
#[sqlx::test(migrations = false)]
async fn upgrading_turns_paths_into_closed_folders(pool: PgPool) {
    let migrations = &strata_server::MIGRATOR.migrations;
    let run = async |step: usize| {
        let sql = migrations[step].sql.clone();
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    };
    run(0).await;
    for folder in [Some("/a/b/c"), Some("/a/b"), Some("/d"), None] {
        sqlx::query(
            "INSERT INTO documents (id, title, owner, keywords, metadata, folder, status,
                 classification, created_at, updated_at, history, classification_history)
             VALUES (gen_random_uuid(), 'old', 'alice', '{}', '{}', $1, 'in_use',
                 'internal', now(), now(), '[]', '[]')",
        )
        .bind(folder)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO settings VALUES ('status_policy', $1)")
        .bind(json!({ "in_use": { "view": ["anyone"], "edit": ["owner"] }, "draft": {} }))
        .execute(&pool)
        .await
        .unwrap();
    run(1).await;

    let folders: Vec<(String, Option<String>, bool)> =
        sqlx::query_as("SELECT path, parent, access IS NULL FROM folders ORDER BY path")
            .fetch_all(&pool)
            .await
            .unwrap();
    let expected = [
        ("/a", None),
        ("/a/b", Some("/a")),
        ("/a/b/c", Some("/a/b")),
        ("/d", None),
    ]
    .map(|(path, parent)| (path.to_owned(), parent.map(str::to_owned), true));
    assert_eq!(folders, expected);
    let policy: Value = sqlx::query_scalar("SELECT value FROM settings")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(policy["in_use"]["move"], json!(["owner"]));
    assert_eq!(policy["draft"], json!({}));
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn documents_are_listed_by_folder(pool: PgPool) {
    let server = server(&pool).await;
    let open = json!({ "edit": ["anyone"] });
    folder(&server, "/sales", open.clone()).await;
    folder(&server, "/sales/offers", open).await;
    for (title, place) in [("Plan", "/sales"), ("Offer", "/sales/offers")] {
        document(&server, "alice", json!({ "title": title, "folder": place })).await;
    }
    document(&server, "alice", json!({ "title": "Note" })).await;

    let titles = async |user: &str, query: &str| {
        let uri = format!("/documents?{query}");
        let (status, documents) = server.send(user, "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        let documents = documents.as_array().unwrap().clone();
        documents
            .iter()
            .map(|d| d["title"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles("bob", "folder=/sales").await, ["Plan"]);
    assert_eq!(titles("bob", "folder=/sales/offers").await, ["Offer"]);
    assert_eq!(titles("alice", "unfiled=true").await, ["Note"]);
    assert!(titles("bob", "unfiled=true").await.is_empty());
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_document_says_what_its_reader_may_do(pool: PgPool) {
    let server = server(&pool).await;
    let access = json!({
        "view": [{ "user": "carol" }],
        "edit": [{ "user": "alice" }],
        "manage": [{ "user": "bob" }],
    });
    folder(&server, "/sales", access).await;
    let body = json!({ "title": "Offer", "folder": "/sales" });
    let offer = document(&server, "alice", body).await;

    let show = async |user: &str| {
        let (_, doc) = server.send(user, "GET", &offer, Value::Null).await;
        (doc["permitted"].clone(), doc["manageable"].clone())
    };
    let in_charge = json!([
        "view",
        "edit",
        "move",
        "change_status",
        "classify",
        "view_audit"
    ]);
    assert_eq!(show("carol").await, (json!(["view"]), json!(false)));
    assert_eq!(show("alice").await, (in_charge.clone(), json!(false)));
    assert_eq!(show("bob").await, (in_charge, json!(true)));
    // Administrators may set access, but do not see the document by that.
    assert_eq!(get(&server, "admin", &offer).await, StatusCode::NOT_FOUND);
}
