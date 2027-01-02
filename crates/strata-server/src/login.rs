//! First setup, signing in and out, and API tokens (ACCESS-11, OPS-02).

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use strata_common::{Identity, SESSION_COOKIE};
use uuid::Uuid;

use crate::error::ApiError;
use crate::identity::{self, Caller, NewToken, SESSION_LIFETIME, SSO_SESSION_LIFETIME};
use crate::{AppState, accounts, audit, password};

/// Wrong passwords in a row before a name is blocked for [`BLOCK`]. Short on
/// purpose: it stops guessing, but nobody can lock others out for long.
const ALLOWED_FAILURES: i32 = 5;
const BLOCK: SignedDuration = SignedDuration::from_mins(1);

/// How long API tokens of single sign-on users may live. The provider has no
/// say over them, so they have to be renewed by somebody it still lets in.
const SSO_TOKEN_DAYS: u32 = 30;

/// What the sign-in page needs to know before anybody is signed in.
#[derive(Debug, Serialize)]
pub struct SignInOptions {
    /// No administrator exists yet; see `POST /setup`.
    pub setup_required: bool,
    /// Signing in through `GET /auth/sso` is possible.
    pub sso: bool,
    /// Larger files are refused, so clients need not even start sending.
    pub max_upload_bytes: u64,
}

/// `GET /auth/options`
pub async fn options(State(state): State<Arc<AppState>>) -> Result<Json<SignInOptions>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(SignInOptions {
        setup_required: !accounts::administrator_exists(&mut conn).await?,
        sso: state.sso.is_some(),
        max_upload_bytes: state.max_upload_bytes,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// From the server's log or configuration: proves access to the machine.
    pub code: String,
    pub name: String,
    pub display_name: Option<String>,
    pub password: String,
}

/// `POST /setup` — create the first administrator, once.
pub async fn setup(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Setup>,
) -> Result<(StatusCode, HeaderMap, Json<Identity>), ApiError> {
    // Compared as hashes, so timing tells nothing about the code.
    if identity::hash_token(&body.code) != identity::hash_token(&state.setup_code) {
        return Err(ApiError::NotAllowed(
            "wrong setup code; it is in the server's log, or in STRATA_SETUP_CODE",
        ));
    }
    let password_hash = password::hash(body.password).await?;

    let mut tx = state.pool.begin().await?;
    accounts::lock_administrators(&mut tx).await?;
    if accounts::administrator_exists(&mut tx).await? {
        return Err(ApiError::Conflict("Strata is already set up".into()));
    }
    let new = accounts::NewUser {
        name: &body.name,
        display_name: body.display_name.as_deref().unwrap_or(&body.name),
        email: None,
        password_hash: Some(password_hash),
        administrator: true,
        sso: None,
    };
    accounts::insert(&mut tx, new).await?;
    let details = json!({ "user": body.name });
    audit::record(
        &mut tx,
        audit::Author::only(&body.name),
        "setup.completed",
        None,
        details,
    )
    .await?;
    let (headers, identity) = start_session(&state, &mut tx, &body.name, false).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, headers, Json(identity)))
}

/// Open a session for a user whose identity is established.
pub(crate) async fn start_session(
    state: &AppState,
    conn: &mut PgConnection,
    user: &str,
    via_sso: bool,
) -> Result<(HeaderMap, Identity), ApiError> {
    identity::remove_expired(&mut *conn).await?;
    let lifetime = if via_sso {
        SSO_SESSION_LIFETIME
    } else {
        SESSION_LIFETIME
    };
    let new = NewToken {
        user,
        kind: "session",
        label: None,
        via_sso,
        expires_at: Some(strata_db::now() + lifetime),
    };
    let (_, token) = identity::issue(&mut *conn, new).await?;
    let details = json!({ "sso": via_sso });
    audit::record(
        &mut *conn,
        audit::Author::only(user),
        "session.started",
        None,
        details,
    )
    .await?;
    let identity = identity::of_user(conn, user).await?;
    let cookie = state.cookie(SESSION_COOKIE, &token, lifetime);
    Ok((set_cookie(&cookie), identity))
}

pub(crate) fn set_cookie(cookie: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(cookie) {
        headers.insert(SET_COOKIE, value);
    }
    headers
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    pub name: String,
    pub password: String,
}

/// `POST /auth/login` — sign in with a password and get a session cookie.
pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Login>,
) -> Result<(HeaderMap, Json<Identity>), ApiError> {
    let name = body.name.trim().to_lowercase();
    check_password(&state, &name, body.password).await?;
    let mut tx = state.pool.begin().await?;
    let (headers, identity) = start_session(&state, &mut tx, &name, false).await?;
    tx.commit().await?;
    Ok((headers, Json(identity)))
}

/// Whether this is the password of an active account; counts failures.
async fn check_password(state: &AppState, name: &str, password: String) -> Result<(), ApiError> {
    if accounts::check_user_name(name).is_err() {
        return Err(ApiError::WrongCredentials);
    }
    let now = strata_db::now();
    // Counted as a failure up front and forgiven on success, so that many
    // guesses at the same time count as many.
    let admitted = sqlx::query(
        "INSERT INTO login_attempts AS a (name, failures, last_attempt_at) VALUES ($1, 1, $2)
         ON CONFLICT (name) DO UPDATE SET failures = a.failures + 1, last_attempt_at = $2,
             blocked_until = CASE WHEN a.failures + 1 >= $3 THEN $4 END
         WHERE a.blocked_until IS NULL OR a.blocked_until <= $2",
    )
    .bind(name)
    .bind(now.to_sqlx())
    .bind(ALLOWED_FAILURES)
    .bind((now + BLOCK).to_sqlx())
    .execute(&state.pool)
    .await?
    .rows_affected();
    if admitted == 0 {
        return Err(ApiError::TooManyAttempts);
    }

    let account: Option<Option<String>> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE name = $1 AND NOT disabled")
            .bind(name)
            .fetch_optional(&state.pool)
            .await?;
    let exists = account.is_some();
    if !password::verify(password, account.flatten()).await? {
        if exists {
            let mut conn = state.pool.acquire().await?;
            audit::record(
                &mut conn,
                audit::Author::only(name),
                "login.failed",
                None,
                json!({}),
            )
            .await?;
        }
        return Err(ApiError::WrongCredentials);
    }
    sqlx::query("DELETE FROM login_attempts WHERE name = $1 OR last_attempt_at < $2")
        .bind(name)
        .bind((now - SignedDuration::from_hours(24)).to_sqlx())
        .execute(&state.pool)
        .await?;
    Ok(())
}

/// `POST /auth/logout` — end the session (or revoke the token) used.
pub async fn logout(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<(StatusCode, HeaderMap), ApiError> {
    if caller.identity.service {
        return Err(ApiError::NotAllowed("services have no session to end"));
    }
    sqlx::query("DELETE FROM tokens WHERE id = $1")
        .bind(caller.token)
        .execute(&state.pool)
        .await?;
    let cookie = state.cookie(SESSION_COOKIE, "", SignedDuration::ZERO);
    Ok((StatusCode::NO_CONTENT, set_cookie(&cookie)))
}

/// `GET /auth/me` — who the caller is.
pub async fn me(caller: Caller) -> Json<Identity> {
    Json(caller.identity)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    pub current: String,
    pub new: String,
}

/// Changes to one's own credentials need a session: a leaked API token must
/// not be enough to take over the account.
fn require_session(caller: &Caller) -> Result<(), ApiError> {
    if caller.session {
        return Ok(());
    }
    Err(ApiError::NotAllowed(
        "sign in to do this; an API token is not enough",
    ))
}

/// `POST /auth/password` — change one's own password. Ends all other
/// sessions and removes all API tokens.
pub async fn change_password(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Json(body): Json<ChangePassword>,
) -> Result<StatusCode, ApiError> {
    require_session(&caller)?;
    let user = &caller.identity.user;
    check_password(&state, user, body.current).await?;
    let hash = password::hash(body.new).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE name = $1")
        .bind(user)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    identity::revoke_all(&mut tx, user, Some(caller.token)).await?;
    audit::record(
        &mut tx,
        audit::Author::only(user),
        "user.password_changed",
        None,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// An API token, without its text.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: Uuid,
    pub label: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub created_at: Timestamp,
    /// Accurate to a few minutes.
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub last_used_at: Timestamp,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub expires_at: Timestamp,
}

/// `GET /auth/tokens` — the caller's API tokens.
pub async fn tokens(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<Json<Vec<ApiToken>>, ApiError> {
    let tokens = sqlx::query_as(
        "SELECT id, label, created_at, last_used_at, expires_at FROM tokens
         WHERE user_name = $1 AND kind = 'api' ORDER BY created_at, id",
    )
    .bind(&caller.identity.user)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(tokens))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateToken {
    /// What the token is for.
    pub label: String,
    /// 1 to 365; at most 30 for sessions from the identity provider.
    pub valid_days: u32,
}

#[derive(Serialize)]
pub struct CreatedToken {
    pub id: Uuid,
    /// Shown once; Strata only keeps a hash.
    pub token: String,
    pub expires_at: Timestamp,
}

/// `POST /auth/tokens` — create an API token that acts as the caller.
pub async fn create_token(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Json(body): Json<CreateToken>,
) -> Result<(StatusCode, Json<CreatedToken>), ApiError> {
    require_session(&caller)?;
    let longest = if caller.via_sso { SSO_TOKEN_DAYS } else { 365 };
    if !(1..=longest).contains(&body.valid_days) {
        return Err(ApiError::Invalid(format!(
            "valid_days must be between 1 and {longest}"
        )));
    }
    if body.label.trim().is_empty() || body.label.chars().count() > 200 {
        return Err(ApiError::Invalid("a label has 1 to 200 characters".into()));
    }
    let user = &caller.identity.user;
    let expires_at = strata_db::now() + SignedDuration::from_hours(24 * i64::from(body.valid_days));
    let mut tx = state.pool.begin().await?;
    let new = NewToken {
        user,
        kind: "api",
        label: Some(&body.label),
        via_sso: caller.via_sso,
        expires_at: Some(expires_at),
    };
    let (id, token) = identity::issue(&mut tx, new).await?;
    let details = json!({ "id": id, "label": body.label, "expires_at": expires_at });
    audit::record(
        &mut tx,
        audit::Author::only(user),
        "token.created",
        None,
        details,
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedToken {
            id,
            token,
            expires_at,
        }),
    ))
}

/// `DELETE /auth/tokens/{id}` — revoke one of the caller's API tokens.
pub async fn revoke_token(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let user = &caller.identity.user;
    let mut tx = state.pool.begin().await?;
    let removed =
        sqlx::query("DELETE FROM tokens WHERE id = $1 AND user_name = $2 AND kind = 'api'")
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if removed == 0 {
        return Err(ApiError::NotFound(format!("you have no API token {id}")));
    }
    audit::record(
        &mut tx,
        audit::Author::only(user),
        "token.revoked",
        None,
        json!({ "id": id }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
