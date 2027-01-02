//! End-to-end tests for accounts, sessions, and API tokens (ACCESS-11).

mod common;

use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Builder;
use axum::http::{HeaderMap, Request, StatusCode};
use common::Server;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_server::AppState;

const PASSWORD: &str = "correct horse battery";

/// An installation set up by `root`, and root's session.
async fn installed(pool: &PgPool) -> (Server, String) {
    let state = AppState::new(pool.clone());
    let code = state
        .pending_setup_code()
        .await
        .unwrap()
        .unwrap()
        .to_owned();
    let server = common::serve_fresh(pool, state);
    let body = json!({ "code": code, "name": "root", "password": PASSWORD });
    let (status, headers, _) = server.exchange(Request::post("/setup"), body).await;
    assert_eq!(status, StatusCode::CREATED);
    (server, session(&headers))
}

/// What a browser sends back after receiving `headers`.
fn session(headers: &HeaderMap) -> String {
    let cookie = headers[SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
    cookie.split(';').next().unwrap().to_owned()
}

fn with(cookie: &str, method: &str, uri: &str) -> Builder {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(COOKIE, cookie)
}

async fn login(server: &Server, name: &str, password: &str) -> (StatusCode, HeaderMap, Value) {
    let body = json!({ "name": name, "password": password });
    server.exchange(Request::post("/auth/login"), body).await
}

async fn status(server: &Server, request: Builder, body: Value) -> StatusCode {
    server.exchange(request, body).await.0
}

async fn create_user(server: &Server, root: &str, name: &str) {
    let body = json!({ "name": name, "password": PASSWORD });
    let created = status(server, with(root, "POST", "/users"), body).await;
    assert_eq!(created, StatusCode::CREATED);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn setup_needs_the_code_and_works_once(pool: PgPool) {
    let state = AppState::new(pool.clone());
    let code = state
        .pending_setup_code()
        .await
        .unwrap()
        .unwrap()
        .to_owned();
    let server = common::serve_fresh(&pool, state);
    let options = || async {
        let request = Request::get("/auth/options");
        server.exchange(request, Value::Null).await.2
    };
    let before = options().await;
    assert_eq!(before["setup_required"], true);
    assert_eq!(before["sso"], false);
    assert!(before["max_upload_bytes"].as_u64().unwrap() > 0);

    let attempt = |code: &str, name: &str, password: &str| {
        let body = json!({ "code": code, "name": name, "password": password });
        status(&server, Request::post("/setup"), body)
    };
    assert_eq!(
        attempt("guess", "root", PASSWORD).await,
        StatusCode::FORBIDDEN
    );
    for (name, password) in [("root", "short"), ("Root", PASSWORD), ("", PASSWORD)] {
        assert_eq!(
            attempt(&code, name, password).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    // Two at the same time: one becomes administrator, the other nothing.
    let results = tokio::join!(
        attempt(&code, "root", PASSWORD),
        attempt(&code, "rival", PASSWORD)
    );
    assert!(
        matches!(
            results,
            (StatusCode::CREATED, StatusCode::CONFLICT)
                | (StatusCode::CONFLICT, StatusCode::CREATED)
        ),
        "{results:?}"
    );
    assert_eq!(options().await["setup_required"], false);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_operator_can_choose_the_setup_code(pool: PgPool) {
    let setup = async |chosen: &str, name: &str| {
        let state = AppState::new(pool.clone()).setup_code(chosen);
        let server = common::serve_fresh(&pool, state);
        let body = json!({ "code": "chosen by operator", "name": name, "password": PASSWORD });
        status(&server, Request::post("/setup"), body).await
    };
    assert_eq!(setup("another one", "root").await, StatusCode::FORBIDDEN);
    assert_eq!(
        setup("chosen by operator", "root").await,
        StatusCode::CREATED
    );
    // It is worth nothing afterwards, also after a restart.
    assert_eq!(
        setup("chosen by operator", "eve").await,
        StatusCode::CONFLICT
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn sessions_start_with_the_password_and_end_with_logout(pool: PgPool) {
    let (server, _) = installed(&pool).await;
    assert_eq!(
        login(&server, "root", "wrong password").await.0,
        StatusCode::UNAUTHORIZED
    );
    let (code, headers, me) = login(&server, "Root", PASSWORD).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(me["user"], "root");
    assert_eq!(me["administrator"], true);

    let cookie = session(&headers);
    let get_me = || status(&server, with(&cookie, "GET", "/auth/me"), Value::Null);
    assert_eq!(get_me().await, StatusCode::OK);
    let logout = with(&cookie, "POST", "/auth/logout");
    assert_eq!(
        status(&server, logout, Value::Null).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(get_me().await, StatusCode::UNAUTHORIZED);

    // Neither the password nor a usable token is in the database.
    let stored: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE name = 'root'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(stored.starts_with("$argon2id$"), "{stored}");
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn sessions_expire(pool: PgPool) {
    let (server, cookie) = installed(&pool).await;
    let get_me = || status(&server, with(&cookie, "GET", "/auth/me"), Value::Null);
    for (change, expected) in [
        ("last_used_at = now() - interval '6 days'", StatusCode::OK),
        (
            "last_used_at = now() - interval '8 days'",
            StatusCode::UNAUTHORIZED,
        ),
        (
            "last_used_at = now(), expires_at = now() - interval '1 second'",
            StatusCode::UNAUTHORIZED,
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE tokens SET {change}")))
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(get_me().await, expected, "{change}");
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn guessing_is_stopped_without_telling_which_names_exist(pool: PgPool) {
    let (server, _) = installed(&pool).await;
    for name in ["root", "nobody"] {
        for _ in 0..5 {
            assert_eq!(
                login(&server, name, "wrong password").await.0,
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            login(&server, name, PASSWORD).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }
    sqlx::query("UPDATE login_attempts SET blocked_until = now()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(login(&server, "root", PASSWORD).await.0, StatusCode::OK);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn changes_from_other_websites_are_refused(pool: PgPool) {
    let (server, cookie) = installed(&pool).await;
    let folder = |path: &str| json!({ "path": path });
    let request = with(&cookie, "POST", "/folders").header("sec-fetch-site", "cross-site");
    assert_eq!(
        status(&server, request, folder("/a")).await,
        StatusCode::FORBIDDEN
    );
    let request = with(&cookie, "POST", "/folders")
        .header("host", "dms.example")
        .header("origin", "http://evil.example");
    assert_eq!(
        status(&server, request, folder("/a")).await,
        StatusCode::FORBIDDEN
    );
    let request = with(&cookie, "POST", "/folders").header("sec-fetch-site", "same-origin");
    assert_eq!(
        status(&server, request, folder("/a")).await,
        StatusCode::CREATED
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn api_tokens_act_as_their_user_but_cannot_take_over_the_account(pool: PgPool) {
    let (server, cookie) = installed(&pool).await;
    let body = json!({ "label": "backup script", "valid_days": 30 });
    let request = with(&cookie, "POST", "/auth/tokens");
    let (code, _, created) = server.exchange(request, body.clone()).await;
    assert_eq!(code, StatusCode::CREATED);

    let bearer = format!("Bearer {}", created["token"].as_str().unwrap());
    let by_token = |method: &str, uri: &str| {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(AUTHORIZATION, &bearer)
    };
    let (_, _, me) = server
        .exchange(by_token("GET", "/auth/me"), Value::Null)
        .await;
    assert_eq!(me["user"], "root");
    let more = by_token("POST", "/auth/tokens");
    assert_eq!(status(&server, more, body).await, StatusCode::FORBIDDEN);
    let change = json!({ "current": PASSWORD, "new": "another long password" });
    let request = by_token("POST", "/auth/password");
    assert_eq!(
        status(&server, request, change).await,
        StatusCode::FORBIDDEN
    );

    // Listed without its text, and gone once revoked.
    let (_, _, list) = server
        .exchange(with(&cookie, "GET", "/auth/tokens"), Value::Null)
        .await;
    assert_eq!(list[0]["label"], "backup script");
    assert!(list[0].get("token").is_none());
    let uri = format!("/auth/tokens/{}", created["id"].as_str().unwrap());
    let revoke = with(&cookie, "DELETE", &uri);
    assert_eq!(
        status(&server, revoke, Value::Null).await,
        StatusCode::NO_CONTENT
    );
    let request = by_token("GET", "/auth/me");
    assert_eq!(
        status(&server, request, Value::Null).await,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_new_password_ends_all_other_sessions(pool: PgPool) {
    let (server, cookie) = installed(&pool).await;
    let other = session(&login(&server, "root", PASSWORD).await.1);
    let change = |current: &str| {
        let body = json!({ "current": current, "new": "another long password" });
        status(&server, with(&cookie, "POST", "/auth/password"), body)
    };
    assert_eq!(change("wrong password").await, StatusCode::UNAUTHORIZED);
    assert_eq!(change(PASSWORD).await, StatusCode::NO_CONTENT);
    for (cookie, expected) in [
        (&cookie, StatusCode::OK),
        (&other, StatusCode::UNAUTHORIZED),
    ] {
        let request = with(cookie, "GET", "/auth/me");
        assert_eq!(status(&server, request, Value::Null).await, expected);
    }
    assert_eq!(
        login(&server, "root", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn disabling_an_account_locks_out_at_once(pool: PgPool) {
    let (server, root) = installed(&pool).await;
    create_user(&server, &root, "bob").await;
    let bob = session(&login(&server, "bob", PASSWORD).await.1);

    let request = with(&root, "PATCH", "/users/bob");
    let (code, _, user) = server.exchange(request, json!({ "disabled": true })).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(user["disabled"], true);
    let request = with(&bob, "GET", "/auth/me");
    assert_eq!(
        status(&server, request, Value::Null).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&server, "bob", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn an_installation_never_loses_its_last_administrator(pool: PgPool) {
    let (server, root) = installed(&pool).await;
    for change in [
        json!({ "disabled": true }),
        json!({ "administrator": false }),
    ] {
        let request = with(&root, "PATCH", "/users/root");
        assert_eq!(status(&server, request, change).await, StatusCode::CONFLICT);
    }
    create_user(&server, &root, "bob").await;
    for (user, change) in [
        ("bob", json!({ "administrator": true })),
        ("root", json!({ "administrator": false })),
    ] {
        let uri = format!("/users/{user}");
        let request = with(&root, "PATCH", &uri);
        assert_eq!(status(&server, request, change).await, StatusCode::OK);
    }
    let request = with(&root, "GET", "/users");
    assert_eq!(
        status(&server, request, Value::Null).await,
        StatusCode::FORBIDDEN,
        "root is an ordinary user now"
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn administration_is_for_administrators(pool: PgPool) {
    let server = common::serve(&pool, AppState::new(pool.clone())).await;
    for (method, uri, body) in [
        ("GET", "/users", Value::Null),
        ("POST", "/users", json!({ "name": "eve" })),
        ("PATCH", "/users/alice", json!({ "administrator": true })),
        ("GET", "/groups", Value::Null),
        ("POST", "/groups", json!({ "name": "x" })),
        ("DELETE", "/groups/records", Value::Null),
        ("PUT", "/groups/records/members/alice", Value::Null),
        ("PUT", "/policy/status", json!({})),
        ("PUT", "/retention/plan", json!([])),
        ("POST", "/retention/sweep", Value::Null),
        ("GET", "/events/status", Value::Null),
        ("GET", "/audit", Value::Null),
        ("POST", "/folders", json!({ "path": "/mine" })),
    ] {
        let (code, answer) = server.send("alice", method, uri, body).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{method} {uri}: {answer}");
    }
    let (_, directory) = server.send("alice", "GET", "/directory", Value::Null).await;
    assert_eq!(
        directory["groups"],
        json!(["accounting", "aurora", "records"])
    );
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn a_group_can_be_deleted_once_nothing_mentions_it(pool: PgPool) {
    let server = common::serve(&pool, AppState::new(pool.clone())).await;
    let list = json!({ "view": [{ "group": "records" }] });
    let body = json!({ "path": "/files", "access": list });
    let (_, folder) = server.send("admin", "POST", "/folders", body).await;
    let delete = || server.send("admin", "DELETE", "/groups/records", Value::Null);
    assert_eq!(delete().await.0, StatusCode::CONFLICT);
    let uri = format!("/folders/{}/access", folder["id"].as_str().unwrap());
    server.send("admin", "PUT", &uri, Value::Null).await;
    assert_eq!(delete().await.0, StatusCode::NO_CONTENT);
    assert_eq!(delete().await.0, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_workflow_engine_has_an_identity_of_its_own(pool: PgPool) {
    let state = AppState::new(pool.clone());
    state.set_workflow_token(Some("old token")).await.unwrap();
    state.set_workflow_token(Some("new token")).await.unwrap();
    let server = common::serve(&pool, state).await;
    let request = |token: &str, uri: &str| {
        Request::get(uri.to_owned()).header(AUTHORIZATION, format!("Bearer {token}"))
    };
    let (code, _, me) = server
        .exchange(request("new token", "/auth/me"), Value::Null)
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        (&me["user"], &me["service"]),
        (&json!("workflow"), &json!(true))
    );
    for (token, uri, expected) in [
        ("new token", "/events/status", StatusCode::OK),
        ("new token", "/users", StatusCode::FORBIDDEN),
        ("old token", "/auth/me", StatusCode::UNAUTHORIZED),
    ] {
        assert_eq!(
            status(&server, request(token, uri), Value::Null).await,
            expected
        );
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn an_operator_can_reset_a_forgotten_password(pool: PgPool) {
    let (server, cookie) = installed(&pool).await;
    let password = strata_server::reset_password(&pool, "root").await.unwrap();
    assert_eq!(
        status(&server, with(&cookie, "GET", "/auth/me"), Value::Null).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(login(&server, "root", &password).await.0, StatusCode::OK);
    for name in ["nobody", "workflow"] {
        assert!(strata_server::reset_password(&pool, name).await.is_err());
    }
}
