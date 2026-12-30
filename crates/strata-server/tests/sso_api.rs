//! End-to-end tests for single sign-on (ACCESS-11) against a small identity
//! provider that signs real ID tokens and checks PKCE.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Form, State};
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD, Engine};
use common::Server;
use openidconnect::core::{CoreEdDsaPrivateSigningKey, CoreJwsSigningAlgorithm};
use openidconnect::{JsonWebKeyId, PrivateSigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use strata_server::{AppState, SsoConfig};
use uuid::Uuid;

/// The provider: what it will say about the next user, and to whom.
#[derive(Default)]
struct Idp {
    issuer: String,
    /// Claims in the next ID token, on top of the standard ones.
    claims: Value,
    challenge: String,
    key: Option<CoreEdDsaPrivateSigningKey>,
}

type Shared = Arc<Mutex<Idp>>;

fn new_key() -> CoreEdDsaPrivateSigningKey {
    // PKCS#8 for Ed25519 is a fixed prefix followed by 32 random bytes.
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend(Uuid::new_v4().as_bytes());
    der.extend(Uuid::new_v4().as_bytes());
    let label = "PRIVATE KEY";
    let body = BASE64_STANDARD.encode(der);
    let pem = format!("-----BEGIN {label}-----\n{body}\n-----END {label}-----\n");
    CoreEdDsaPrivateSigningKey::from_ed25519_pem(&pem, Some(JsonWebKeyId::new("k1".into())))
        .unwrap()
}

async fn discovery(State(idp): State<Shared>) -> Json<Value> {
    let issuer = idp.lock().unwrap().issuer.clone();
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/keys"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["EdDSA"],
    }))
}

async fn keys(State(idp): State<Shared>) -> Json<Value> {
    let idp = idp.lock().unwrap();
    let key = idp.key.as_ref().unwrap().as_verification_key();
    Json(json!({ "keys": [key] }))
}

async fn token(
    State(idp): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Result<Json<Value>, StatusCode> {
    let idp = idp.lock().unwrap();
    let digest = Sha256::digest(form["code_verifier"].as_bytes());
    if BASE64_URL_SAFE_NO_PAD.encode(digest) != idp.challenge {
        return Err(StatusCode::BAD_REQUEST);
    }
    let now = jiff::Timestamp::now().as_second();
    let mut claims = json!({
        "iss": idp.issuer, "aud": "strata", "iat": now, "exp": now + 60,
    });
    for (name, value) in idp.claims.as_object().unwrap() {
        claims[name] = value.clone();
    }
    let part = |value: &Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
    let header = json!({ "alg": "EdDSA", "kid": "k1" });
    let signed = format!("{}.{}", part(&header), part(&claims));
    let signature = idp
        .key
        .as_ref()
        .unwrap()
        .sign(&CoreJwsSigningAlgorithm::EdDsa, signed.as_bytes())
        .unwrap();
    let signature = BASE64_URL_SAFE_NO_PAD.encode(signature);
    Ok(Json(json!({
        "access_token": "unused",
        "token_type": "Bearer",
        "id_token": format!("{signed}.{signature}"),
    })))
}

async fn setup(pool: &PgPool, create_accounts: bool) -> (Server, Shared) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let idp = Arc::new(Mutex::new(Idp {
        issuer: issuer.clone(),
        key: Some(new_key()),
        ..Idp::default()
    }));
    let router = Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/keys", get(keys))
        .route("/token", post(token))
        .with_state(idp.clone());
    tokio::spawn(async move { axum::serve(listener, router).await });

    let state = AppState::new(pool.clone())
        .public_url("https://dms.example/")
        .sso(SsoConfig {
            issuer,
            client_id: "strata".into(),
            client_secret: "secret".into(),
            scopes: vec!["profile".into()],
            groups_claim: "groups".into(),
            create_accounts,
        });
    (common::serve(pool, state).await, idp)
}

fn cookies(headers: &HeaderMap) -> String {
    let pairs: Vec<&str> = headers
        .get_all(SET_COOKIE)
        .iter()
        .map(|c| c.to_str().unwrap())
        .inspect(|cookie| assert!(cookie.contains("; Secure"), "{cookie}"))
        .filter_map(|cookie| cookie.split(';').next())
        .collect();
    pairs.join("; ")
}

/// The parameters in the address the browser is sent to.
fn parameters(headers: &HeaderMap) -> HashMap<String, String> {
    let url = openidconnect::url::Url::parse(headers[LOCATION].to_str().unwrap()).unwrap();
    url.query_pairs().into_owned().collect()
}

/// Go through a sign-in at which the provider reports `claims`. Returns the
/// session, or what went wrong.
async fn sign_in(server: &Server, idp: &Shared, claims: Value) -> Result<String, StatusCode> {
    let (_, headers, _) = server
        .exchange(Request::get("/auth/sso"), Value::Null)
        .await;
    let sent = parameters(&headers);
    assert_eq!(
        sent["redirect_uri"],
        "https://dms.example/api/auth/sso/callback"
    );
    assert_eq!(sent["scope"], "openid profile");
    {
        let mut idp = idp.lock().unwrap();
        idp.challenge = sent["code_challenge"].clone();
        idp.claims = json!({ "nonce": sent["nonce"] });
        for (name, value) in claims.as_object().unwrap() {
            idp.claims[name] = value.clone();
        }
    }
    let uri = format!("/auth/sso/callback?code=abc&state={}", sent["state"]);
    let request = Request::get(uri).header(COOKIE, cookies(&headers));
    let (status, headers, _) = server.exchange(request, Value::Null).await;
    if status != StatusCode::SEE_OTHER {
        return Err(status);
    }
    assert_eq!(headers[LOCATION], "https://dms.example/");
    Ok(cookies(&headers))
}

async fn me(server: &Server, session: &str) -> Value {
    let request = Request::get("/auth/me").header(COOKIE, session);
    server.exchange(request, Value::Null).await.2
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn the_first_sign_in_creates_an_account_with_its_groups(pool: PgPool) {
    let (server, idp) = setup(&pool, true).await;
    let claims = |groups: Value| json!({ "sub": "42", "preferred_username": "Dora", "name": "Dora D.", "groups": groups });
    let groups = json!(["accounting", "unknown to Strata"]);
    let session = sign_in(&server, &idp, claims(groups)).await.unwrap();
    let who = me(&server, &session).await;
    assert_eq!(who["user"], "dora");
    assert_eq!(who["display_name"], "Dora D.");
    assert_eq!(who["groups"], json!(["accounting"]));
    assert_eq!(who["administrator"], false);

    // Later sign-ins update the groups, but not those set in Strata, and
    // recognize the user under a new name.
    server
        .send("admin", "PUT", "/groups/aurora/members/dora", Value::Null)
        .await;
    let mut renamed = claims(json!("records"));
    renamed["preferred_username"] = json!("dora.new");
    let session = sign_in(&server, &idp, renamed).await.unwrap();
    let who = me(&server, &session).await;
    assert_eq!(who["user"], "dora");
    assert_eq!(who["groups"], json!(["aurora", "records"]));

    // API tokens must be renewed by somebody the provider still lets in.
    let body = |days: u32| json!({ "label": "x", "valid_days": days });
    for (days, expected) in [
        (31, StatusCode::UNPROCESSABLE_ENTITY),
        (30, StatusCode::CREATED),
    ] {
        let request = Request::post("/auth/tokens").header(COOKIE, &session);
        assert_eq!(server.exchange(request, body(days)).await.0, expected);
    }
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn existing_accounts_are_only_linked_by_an_administrator(pool: PgPool) {
    let (server, idp) = setup(&pool, true).await;
    let claims = json!({ "sub": "7", "preferred_username": "admin" });
    assert_eq!(
        sign_in(&server, &idp, claims.clone()).await,
        Err(StatusCode::FORBIDDEN),
        "calling yourself admin at the provider must not be enough"
    );
    let link = json!({ "sso_subject": "7" });
    let (status, _) = server.send("admin", "PATCH", "/users/admin", link).await;
    assert_eq!(status, StatusCode::OK);
    let session = sign_in(&server, &idp, claims.clone()).await.unwrap();
    assert_eq!(me(&server, &session).await["administrator"], true);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn accounts_can_be_required_and_disabled(pool: PgPool) {
    let (server, idp) = setup(&pool, false).await;
    let claims = json!({ "sub": "9", "preferred_username": "erin" });
    let refused = Err(StatusCode::FORBIDDEN);
    assert_eq!(sign_in(&server, &idp, claims.clone()).await, refused);
    let body = json!({ "name": "erin", "sso_subject": "9" });
    server.send("admin", "POST", "/users", body).await;
    assert!(sign_in(&server, &idp, claims.clone()).await.is_ok());
    let body = json!({ "disabled": true });
    server.send("admin", "PATCH", "/users/erin", body).await;
    assert_eq!(sign_in(&server, &idp, claims).await, refused);
}

#[sqlx::test(migrator = "strata_server::MIGRATOR")]
async fn forged_or_foreign_answers_are_refused(pool: PgPool) {
    let (server, idp) = setup(&pool, true).await;
    for wrong in [
        json!({ "nonce": "replayed" }),
        json!({ "aud": "another application" }),
        json!({ "iss": "https://evil.example" }),
        json!({ "exp": 1 }),
    ] {
        let mut claims = json!({ "sub": "1", "preferred_username": "mallory" });
        for (name, value) in wrong.as_object().unwrap() {
            claims[name] = value.clone();
        }
        let result = sign_in(&server, &idp, claims).await;
        assert_eq!(result, Err(StatusCode::FORBIDDEN), "{wrong}");
    }

    // A callback in a browser that did not start the sign-in.
    let (_, headers, _) = server
        .exchange(Request::get("/auth/sso"), Value::Null)
        .await;
    for request in [
        Request::get("/auth/sso/callback?code=abc&state=x"),
        Request::get("/auth/sso/callback?code=abc&state=x").header(COOKIE, cookies(&headers)),
    ] {
        let (status, _, _) = server.exchange(request, Value::Null).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    // A person is taken back to the sign-in page instead.
    let request = Request::get("/auth/sso/callback?code=abc&state=x")
        .header("accept", "text/html,application/xhtml+xml");
    let (status, headers, _) = server.exchange(request, Value::Null).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(
        headers["location"],
        "https://dms.example/sign-in?sso=failed"
    );
    let created: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE name = 'mallory'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(created, 0);
}
