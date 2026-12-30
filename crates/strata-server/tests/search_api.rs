//! End-to-end tests for the search facade (SEARCH-01 … SEARCH-05) and its
//! inputs: extracted full text (CAPTURE-07) and the indexing fields on
//! documents (CAPTURE-08).
//!
//! These drive the real router in-process, exactly like the other API
//! tests: a signed-in caller, JSON in and out.

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::Server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::AppState;

async fn server(pool: PgPool) -> Server {
    for path in [
        "/finance/invoices",
        "/finance/reports",
        "/hr",
        "/strategy",
        "/archive/2026",
        "/inbox",
    ] {
        common::open_folder(&pool, path).await;
    }
    common::serve(&pool, AppState::new(pool.clone())).await
}

/// Send one request as `user` (with optional comma-separated groups) and
/// return status code plus parsed JSON body.
async fn send(
    server: &Server,
    method: &str,
    uri: &str,
    identity: Option<(&str, &str)>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some((user, groups)) = identity {
        request = request.header(common::USER, user);
        if !groups.is_empty() {
            request = request.header(common::GROUPS, groups);
        }
    }
    let request = match body {
        Some(json) => request
            .header("content-type", "application/json")
            .body(Body::from(json.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();

    let response = server.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

/// Register a document from `body` and move it to `in_use`, so the baseline
/// policy lets anyone view (and therefore find) it. Returns the record.
async fn create_active_document(server: &Server, user: &str, body: Value) -> Value {
    let (status, doc) = send(
        server,
        "POST",
        "/documents",
        Some((user, "")),
        Some(common::filed(body)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = doc["id"].as_str().unwrap();
    let (status, doc) = send(
        server,
        "POST",
        &format!("/documents/{id}/status"),
        Some((user, "")),
        Some(json!({ "to": "in_use" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    doc
}

fn hit_titles(response: &Value) -> Vec<&str> {
    response["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["title"].as_str().unwrap())
        .collect()
}

// ---------------------------------------------------------------- SEARCH-01

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn full_text_search_covers_extracted_text_title_and_keywords(pool: PgPool) {
    let server = server(pool).await;
    let report = create_active_document(&server, "alice", json!({ "title": "Q3 Report" })).await;
    let report_id = report["id"].as_str().unwrap();
    create_active_document(
        &server,
        "alice",
        json!({ "title": "Cafeteria menu", "keywords": ["catering"] }),
    )
    .await;

    let (status, _) = send(
        &server,
        "PUT",
        &format!("/documents/{report_id}/text"),
        Some(("alice", "")),
        Some(json!({ "text": "The quarterly turbine maintenance was completed on schedule." })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // A word only present in the OCR-extracted text.
    let (status, found) = send(
        &server,
        "GET",
        "/search?text=turbine",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 1);
    assert_eq!(hit_titles(&found), ["Q3 Report"]);

    // A word only present in a keyword.
    let (_, found) = send(
        &server,
        "GET",
        "/search?text=catering",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(hit_titles(&found), ["Cafeteria menu"]);

    // Every word must occur somewhere: title + extracted text mix matches,
    // an extra unmatched word does not.
    let (_, found) = send(
        &server,
        "GET",
        "/search?text=report%20turbine",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 1);
    let (_, found) = send(
        &server,
        "GET",
        "/search?text=turbine%20catering",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 0);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn full_text_hits_carry_a_snippet_of_the_matched_text(pool: PgPool) {
    let server = server(pool).await;
    let doc = create_active_document(&server, "alice", json!({ "title": "Handbook" })).await;
    let id = doc["id"].as_str().unwrap();

    let filler = "lorem ipsum ".repeat(30);
    let text = format!("{filler}the turbine schedule follows {filler}");
    send(
        &server,
        "PUT",
        &format!("/documents/{id}/text"),
        Some(("alice", "")),
        Some(json!({ "text": text })),
    )
    .await;

    let (_, found) = send(
        &server,
        "GET",
        "/search?text=turbine",
        Some(("bob", "")),
        None,
    )
    .await;
    let snippet = found["hits"][0]["snippet"].as_str().unwrap();
    assert!(snippet.contains("turbine schedule"));
    // Both sides were truncated, so both ellipses are present.
    assert!(snippet.starts_with('…') && snippet.ends_with('…'));
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn search_never_reveals_documents_the_caller_may_not_view(pool: PgPool) {
    let server = server(pool).await;
    // A draft is visible only to its owner under the baseline policy.
    let (status, doc) = send(
        &server,
        "POST",
        "/documents",
        Some(("bob", "")),
        Some(common::filed(
            json!({ "title": "Secret acquisition plan", "keywords": ["confidential"] }),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = doc["id"].as_str().unwrap();

    let (_, found) = send(
        &server,
        "GET",
        "/search?text=acquisition",
        Some(("alice", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 0);

    let (_, found) = send(
        &server,
        "GET",
        "/search?text=acquisition",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 1);

    // The same rule holds for reference resolution: not viewable reads as
    // not found, never as forbidden.
    let (status, _) = send(
        &server,
        "GET",
        &format!("/refs/strata:doc:{id}"),
        Some(("alice", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------- SEARCH-02

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn boolean_filters_combine_fields_operators_and_parentheses(pool: PgPool) {
    let server = server(pool).await;
    create_active_document(
        &server,
        "alice",
        json!({
            "title": "Invoice 2201", "doc_type": "invoice", "team": "finance",
            "metadata": { "customer": "ACME" }
        }),
    )
    .await;
    create_active_document(
        &server,
        "alice",
        json!({
            "title": "Invoice 2202", "doc_type": "invoice", "team": "sales",
            "keywords": ["urgent"]
        }),
    )
    .await;
    create_active_document(
        &server,
        "alice",
        json!({ "title": "Hiring contract", "doc_type": "contract", "team": "hr" }),
    )
    .await;

    let query = "type:invoice%20AND%20(team:finance%20OR%20keyword:urgent)";
    let (status, found) = send(
        &server,
        "GET",
        &format!("/search?filter={query}"),
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 2);

    let (_, found) = send(
        &server,
        "GET",
        "/search?filter=type:invoice%20NOT%20team:sales",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(hit_titles(&found), ["Invoice 2201"]);

    // Free metadata is reachable as meta.<key>; matching ignores case.
    let (_, found) = send(
        &server,
        "GET",
        "/search?filter=meta.customer:acme",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(hit_titles(&found), ["Invoice 2201"]);

    // Filters and full text combine on the one surface (SEARCH-05).
    let (_, found) = send(
        &server,
        "GET",
        "/search?filter=type:invoice&text=hiring",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 0);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn malformed_filters_and_unknown_fields_are_rejected(pool: PgPool) {
    let server = server(pool).await;
    create_active_document(&server, "alice", json!({ "title": "Anything" })).await;

    let (status, body) = send(
        &server,
        "GET",
        "/search?filter=type:invoice%20AND%20(team:finance",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("invalid filter"));

    // A typo in a field name fails loudly instead of matching nothing.
    let (status, body) = send(
        &server,
        "GET",
        "/search?filter=tema:finance",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("unknown field 'tema'")
    );
}

// ---------------------------------------------------------------- SEARCH-03

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn folder_listing_walks_the_filing_tree_with_subtree_counts(pool: PgPool) {
    let server = server(pool).await;
    for (title, folder) in [
        ("Invoice A", "/finance/invoices"),
        ("Invoice B", "/finance/invoices"),
        ("Annual report", "/finance/reports"),
        ("Onboarding", "/hr"),
    ] {
        create_active_document(
            &server,
            "alice",
            json!({ "title": title, "folder": folder }),
        )
        .await;
    }
    // Unfiled documents appear in search but not in the folder tree.
    create_active_document(
        &server,
        "alice",
        json!({ "title": "Loose note", "folder": null }),
    )
    .await;

    let (status, root) = send(&server, "GET", "/search/folders", Some(("bob", "")), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(root["folder"], "/");
    assert_eq!(
        root["subfolders"],
        json!([
            { "path": "/finance", "name": "finance", "documents": 3 },
            { "path": "/hr", "name": "hr", "documents": 1 },
        ])
    );
    assert_eq!(root["documents"].as_array().unwrap().len(), 0);

    let (_, finance) = send(
        &server,
        "GET",
        "/search/folders?under=%2Ffinance",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(finance["subfolders"][0]["name"], "invoices");
    assert_eq!(finance["subfolders"][0]["documents"], 2);
    assert_eq!(finance["subfolders"][1]["name"], "reports");

    let (_, invoices) = send(
        &server,
        "GET",
        "/search/folders?under=%2Ffinance%2Finvoices",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(invoices["subfolders"].as_array().unwrap().len(), 0);
    assert_eq!(invoices["documents"].as_array().unwrap().len(), 2);

    // The folder parameter scopes regular search to a subtree.
    let (_, found) = send(
        &server,
        "GET",
        "/search?folder=%2Ffinance",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 3);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn folder_counts_exclude_documents_the_caller_may_not_view(pool: PgPool) {
    let server = server(pool).await;
    create_active_document(
        &server,
        "alice",
        json!({ "title": "Public plan", "folder": "/strategy" }),
    )
    .await;
    // Bob's draft in the same folder is invisible to others.
    send(
        &server,
        "POST",
        "/documents",
        Some(("bob", "")),
        Some(json!({ "title": "Secret plan", "folder": "/strategy" })),
    )
    .await;

    let (_, root) = send(&server, "GET", "/search/folders", Some(("alice", "")), None).await;
    assert_eq!(root["subfolders"][0]["documents"], 1);

    let (_, root) = send(&server, "GET", "/search/folders", Some(("bob", "")), None).await;
    assert_eq!(root["subfolders"][0]["documents"], 2);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn folder_paths_are_normalized_and_garbage_is_rejected(pool: PgPool) {
    let server = server(pool).await;
    let (status, doc) = send(
        &server,
        "POST",
        "/documents",
        Some(("alice", "")),
        Some(json!({ "title": "Messy path", "folder": "finance//invoices/" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(doc["folder"], "/finance/invoices");

    let (status, _) = send(
        &server,
        "POST",
        "/documents",
        Some(("alice", "")),
        Some(json!({ "title": "No folder at all", "folder": "///" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn timeline_buckets_matches_by_registration_time(pool: PgPool) {
    let server = server(pool).await;
    let doc = create_active_document(&server, "alice", json!({ "title": "One" })).await;
    create_active_document(&server, "alice", json!({ "title": "Two" })).await;
    let created_at = doc["created_at"].as_str().unwrap();

    let (status, buckets) = send(
        &server,
        "GET",
        "/search/timeline?granularity=month",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Both documents were just registered, so one bucket holds them both,
    // named after the (UTC) month they were created in.
    assert_eq!(buckets, json!([{ "period": &created_at[..7], "count": 2 }]));

    let (_, buckets) = send(
        &server,
        "GET",
        "/search/timeline?granularity=year",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(buckets[0]["period"], &created_at[..4]);

    // The time range narrows the histogram like any other search.
    let (_, buckets) = send(
        &server,
        "GET",
        "/search/timeline?created_after=2099-01-01T00:00:00Z",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(buckets.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn created_range_filters_search_results(pool: PgPool) {
    let server = server(pool).await;
    create_active_document(&server, "alice", json!({ "title": "Fresh" })).await;

    let (_, found) = send(
        &server,
        "GET",
        "/search?created_after=2000-01-01T00:00:00Z&created_before=2099-01-01T00:00:00Z",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 1);

    let (_, found) = send(
        &server,
        "GET",
        "/search?created_before=2000-01-01T00:00:00Z",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 0);
}

// ---------------------------------------------------------------- SEARCH-04

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn every_hit_carries_a_stable_reference_that_resolves(pool: PgPool) {
    let server = server(pool).await;
    let doc = create_active_document(&server, "alice", json!({ "title": "Linked" })).await;
    let id = doc["id"].as_str().unwrap();

    let (_, found) = send(
        &server,
        "GET",
        "/search?text=linked",
        Some(("bob", "")),
        None,
    )
    .await;
    let reference = found["hits"][0]["reference"].as_str().unwrap();
    assert_eq!(reference, format!("strata:doc:{id}"));

    let (status, resolved) = send(
        &server,
        "GET",
        &format!("/refs/{reference}"),
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resolved["title"], "Linked");

    // The reference survives refiling: identity is the ID, not the path.
    let (status, _) = send(
        &server,
        "PATCH",
        &format!("/documents/{id}"),
        Some(("alice", "")),
        Some(json!({ "folder": "/archive/2026" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, resolved) = send(
        &server,
        "GET",
        &format!("/refs/{reference}"),
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resolved["folder"], "/archive/2026");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn malformed_references_are_bad_requests(pool: PgPool) {
    let server = server(pool).await;
    let (status, _) = send(
        &server,
        "GET",
        "/refs/https:%2F%2Fexample.com",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = send(
        &server,
        "GET",
        "/refs/strata:doc:not-a-uuid",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

// ------------------------------------------------- CAPTURE-07 / CAPTURE-08

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn extracted_text_is_stored_per_document_and_permission_checked(pool: PgPool) {
    let server = server(pool).await;
    let doc = create_active_document(&server, "alice", json!({ "title": "Scan" })).await;
    let id = doc["id"].as_str().unwrap();

    let (status, _) = send(
        &server,
        "GET",
        &format!("/documents/{id}/text"),
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // An in_use document is editable by anyone under the baseline policy —
    // this is what lets a workflow OCR step (its own principal) supply text.
    let (status, stored) = send(
        &server,
        "PUT",
        &format!("/documents/{id}/text"),
        Some(("ocr-worker", "")),
        Some(json!({ "text": "extracted words" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stored["extracted_by"], "ocr-worker");

    let (status, fetched) = send(
        &server,
        "GET",
        &format!("/documents/{id}/text"),
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["text"], "extracted words");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn patch_updates_indexing_fields_and_search_sees_them_immediately(pool: PgPool) {
    let server = server(pool).await;
    let doc = create_active_document(&server, "alice", json!({ "title": "Untagged" })).await;
    let id = doc["id"].as_str().unwrap();

    let (status, updated) = send(
        &server,
        "PATCH",
        &format!("/documents/{id}"),
        Some(("alice", "")),
        Some(json!({
            "keywords": ["urgent"],
            "metadata": { "customer": "ACME" },
            "folder": "inbox/"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["keywords"], json!(["urgent"]));
    assert_eq!(updated["folder"], "/inbox");

    let (_, found) = send(
        &server,
        "GET",
        "/search?filter=keyword:urgent%20meta.customer:acme%20folder:%2Finbox",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 1);
}

// ---------------------------------------------------------------- SEARCH-05

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn limit_caps_hits_while_total_reports_all_matches_newest_first(pool: PgPool) {
    let server = server(pool).await;
    for title in ["First", "Second", "Third"] {
        create_active_document(
            &server,
            "alice",
            json!({ "title": title, "doc_type": "note" }),
        )
        .await;
    }

    let (_, found) = send(
        &server,
        "GET",
        "/search?filter=type:note&limit=2",
        Some(("bob", "")),
        None,
    )
    .await;
    assert_eq!(found["total"], 3);
    assert_eq!(found["hits"].as_array().unwrap().len(), 2);
}

async fn search(server: &Server, query: &[(&str, &str)]) -> Value {
    let query: Vec<String> = query
        .iter()
        .map(|(key, value)| {
            let value: String = value
                .bytes()
                .map(|byte| match byte {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (byte as char).to_string(),
                    _ => format!("%{byte:02X}"),
                })
                .collect();
            format!("{key}={value}")
        })
        .collect();
    let uri = format!("/search?{}", query.join("&"));
    let (status, found) = server.send("bob", "GET", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    found
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn words_are_found_inside_others_in_other_forms_and_as_phrases(pool: PgPool) {
    let server = server(pool).await;
    for title in [
        "Mietvertrag Halle",
        "Verträge 2026",
        "100%_sicher",
        "Annual report",
    ] {
        create_active_document(&server, "alice", json!({ "title": title })).await;
    }
    let titles = |found: Value| {
        let mut titles: Vec<String> = hit_titles(&found).into_iter().map(str::to_owned).collect();
        titles.sort();
        titles
    };
    let all = ["Mietvertrag Halle", "Verträge 2026"];
    assert_eq!(titles(search(&server, &[("text", "VERTRAG")]).await), all);
    // The same letter, composed and as letter plus accent.
    let decomposed = "vertra\u{308}ge";
    let found = search(&server, &[("text", decomposed)]).await;
    assert!(titles(found).contains(&"Verträge 2026".to_owned()));
    let found = search(&server, &[("text", "reports")]).await;
    assert_eq!(titles(found), ["Annual report"]);
    // Quotes ask for exactly that; `%` and `_` are ordinary characters.
    let found = search(&server, &[("text", "\"reports\"")]).await;
    assert_eq!(found["total"], 0);
    let found = search(&server, &[("text", "\"annual  report\"")]).await;
    assert_eq!(found["total"], 1);
    assert_eq!(search(&server, &[("text", "0%_s")]).await["total"], 1);
    assert_eq!(search(&server, &[("text", "a_n")]).await["total"], 0);
    // Short words do not get in the way, but count.
    let found = search(&server, &[("text", "the report zu an")]).await;
    assert_eq!(found["total"], 1);
    assert_eq!(search(&server, &[("text", "report xy")]).await["total"], 0);
    // On their own, they find words that begin like them.
    assert_eq!(search(&server, &[("text", "ha")]).await["total"], 1);
    assert_eq!(search(&server, &[("text", "ll")]).await["total"], 0);
    assert_eq!(search(&server, &[("text", "\"ll\"")]).await["total"], 1);
    assert_eq!(search(&server, &[("text", "'\\")]).await["total"], 0);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn better_matches_come_first_and_pages_continue(pool: PgPool) {
    let server = server(pool).await;
    let mentioned = create_active_document(&server, "alice", json!({ "title": "Memo" })).await;
    create_active_document(&server, "alice", json!({ "title": "Turbinenhalle" })).await;
    let tagged = json!({ "title": "Plan", "keywords": ["turbinen"] });
    create_active_document(&server, "alice", tagged).await;
    let uri = format!("/documents/{}/text", mentioned["id"].as_str().unwrap());
    let text = json!({ "text": "Nebenbei: die Turbinen laufen." });
    server.send("alice", "PUT", &uri, text).await;

    let found = search(&server, &[("text", "turbinen")]).await;
    assert_eq!(hit_titles(&found), ["Turbinenhalle", "Plan", "Memo"]);
    let page = [("text", "turbinen"), ("limit", "1"), ("offset", "1")];
    let found = search(&server, &page).await;
    assert_eq!(found["total"], 3);
    assert_eq!(hit_titles(&found), ["Plan"]);
    assert_eq!(
        hit_titles(&search(&server, &[("offset", "9")]).await).len(),
        0
    );

    // Only another form of the word is there to show.
    let found = search(&server, &[("text", "turbine nebenbei")]).await;
    let snippet = found["hits"][0]["snippet"].as_str().unwrap();
    assert!(snippet.contains("Turbinen laufen"), "{snippet}");
    let found = search(&server, &[("text", "läuft turbinen")]).await;
    assert_eq!(found["total"], 0);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn fields_compare_as_numbers_and_dates(pool: PgPool) {
    let server = server(pool).await;
    for (title, metadata) in [
        ("small", json!({ "amount": "9.5", "due": "2026-02-01" })),
        ("large", json!({ "amount": "1000", "due": "2027-01-15" })),
        ("odd", json!({ "amount": "many", "due": "soon" })),
        ("none", json!({})),
    ] {
        let body = json!({ "title": title, "metadata": metadata });
        create_active_document(&server, "alice", body).await;
    }
    let cases: [(&str, &[&str]); 8] = [
        ("meta.amount:>9", &["large", "small"]),
        ("meta.amount:<=9.5", &["small"]),
        ("NOT meta.amount:>9", &["none", "odd"]),
        ("meta.due:>=2026-02-01 meta.due:<2027-01-01", &["small"]),
        ("NOT meta.amount:9.5", &["none", "odd", "large"]),
        ("created:<2000-01-01", &[]),
        ("title:small OR title:odd", &["odd", "small"]),
        ("text:missing", &[]),
    ];
    for (filter, expected) in cases {
        let found = search(&server, &[("filter", filter)]).await;
        assert_eq!(hit_titles(&found), expected, "{filter}");
    }
    for bad in ["meta.amount:>many", "created:yesterday", "title:>5"] {
        let uri = format!("/search?filter={}", bad.replace('>', "%3E"));
        let (status, _) = server.send("bob", "GET", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}
