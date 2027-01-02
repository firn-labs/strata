//! Who is calling (ACCESS-11).
//!
//! Every request carries a token: browsers send it as a session cookie,
//! everything else as `Authorization: Bearer`. The database only knows
//! hashes of tokens.

use std::sync::Arc;

use axum::extract::{FromRequestParts, MatchedPath};
use axum::http::Method;
use axum::http::header::{AUTHORIZATION, COOKIE, HOST, ORIGIN};
use axum::http::request::Parts;
use chacha20poly1305::aead::OsRng;
use chacha20poly1305::aead::rand_core::RngCore;
use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::ToSqlx;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use strata_common::{
    Actor, Identity, ON_BEHALF_OF, RUN, SESSION_COOKIE, Via, bearer_token, cookie, is_cross_origin,
};
use uuid::Uuid;

use crate::AppState;
use crate::error::ApiError;

/// A session ends after this long without a request…
const SESSION_IDLE: SignedDuration = SignedDuration::from_hours(7 * 24);
/// …and in any case after this long.
pub(crate) const SESSION_LIFETIME: SignedDuration = SignedDuration::from_hours(30 * 24);
/// Sessions from the identity provider end sooner, so that somebody locked
/// out there is locked out here within a working day.
pub(crate) const SSO_SESSION_LIFETIME: SignedDuration = SignedDuration::from_hours(12);

/// The user every Strata workflow engine acts as.
pub const WORKFLOW_USER: &str = "workflow";

/// The caller with everything known about the token used.
pub struct Caller {
    /// Whose rights count.
    pub identity: Identity,
    /// The service making the request for them, if it is not their own.
    pub via: Option<Via>,
    pub token: Uuid,
    /// Signed in through a browser session, not with an API token.
    pub session: bool,
    pub via_sso: bool,
}

impl Caller {
    pub fn actor(&self) -> Actor {
        Actor {
            via: self.via.clone(),
            ..self.identity.clone().into_actor()
        }
    }
}

/// What a service may do for somebody else: what the steps of a workflow
/// need, and nothing that concerns accounts or rights.
const DELEGABLE: [(Method, &str); 6] = [
    (Method::GET, "/documents/{id}"),
    (Method::PATCH, "/documents/{id}"),
    (Method::POST, "/documents/{id}/status"),
    (Method::GET, "/search"),
    (Method::POST, "/notifications"),
    (Method::POST, "/calls"),
];

/// The authenticated caller, as the permission rules see them.
pub struct Principal(pub Actor);

/// A caller who is an administrator.
pub struct Administrator(pub Actor);

/// An administrator or a Strata service: for operations that belong to
/// nobody in particular.
pub struct Operator(pub Actor);

/// 256 bits nobody can guess, as text.
pub(crate) fn random_secret() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Tokens are random, so a plain fast hash protects them well enough.
pub(crate) fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub(crate) struct NewToken<'a> {
    pub user: &'a str,
    pub kind: &'static str,
    pub label: Option<&'a str>,
    pub via_sso: bool,
    pub expires_at: Option<Timestamp>,
}

/// Issue a token. This is the only time its text is known.
pub(crate) async fn issue(
    conn: &mut PgConnection,
    new: NewToken<'_>,
) -> Result<(Uuid, String), ApiError> {
    let id = Uuid::new_v4();
    let token = random_secret();
    sqlx::query(
        "INSERT INTO tokens (id, hash, user_name, kind, label, via_sso,
             created_at, last_used_at, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $8)",
    )
    .bind(id)
    .bind(hash_token(&token))
    .bind(new.user)
    .bind(new.kind)
    .bind(new.label)
    .bind(new.via_sso)
    .bind(strata_db::now().to_sqlx())
    .bind(new.expires_at.map(|at| at.to_sqlx()))
    .execute(conn)
    .await?;
    Ok((id, token))
}

/// The identity of an account, for answering a sign-in.
pub(crate) async fn of_user(conn: &mut PgConnection, user: &str) -> Result<Identity, ApiError> {
    let (display_name, administrator, service, groups) = sqlx::query_as(
        "SELECT display_name, administrator, service,
                ARRAY(SELECT DISTINCT group_name FROM group_members
                      WHERE user_name = name ORDER BY group_name)
         FROM users WHERE name = $1",
    )
    .bind(user)
    .fetch_one(conn)
    .await?;
    Ok(Identity {
        user: user.to_owned(),
        display_name,
        groups,
        administrator,
        service,
    })
}

/// End every session and API token of a user, except `keep`.
pub(crate) async fn revoke_all(
    conn: &mut PgConnection,
    user: &str,
    keep: Option<Uuid>,
) -> Result<(), ApiError> {
    sqlx::query("DELETE FROM tokens WHERE user_name = $1 AND id IS DISTINCT FROM $2")
        .bind(user)
        .bind(keep)
        .execute(conn)
        .await?;
    Ok(())
}

/// Make `token` the only one that identifies the service `user`.
pub(crate) async fn replace_service_token(
    conn: &mut PgConnection,
    user: &str,
    token: Option<&str>,
) -> Result<(), ApiError> {
    let hash = token.map(hash_token);
    sqlx::query("DELETE FROM tokens WHERE user_name = $1 AND hash IS DISTINCT FROM $2")
        .bind(user)
        .bind(&hash)
        .execute(&mut *conn)
        .await?;
    if let Some(hash) = hash {
        sqlx::query(
            "INSERT INTO tokens (id, hash, user_name, kind, created_at, last_used_at)
             VALUES ($1, $2, $3, 'service', $4, $4) ON CONFLICT (hash) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(hash)
        .bind(user)
        .bind(strata_db::now().to_sqlx())
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Remove tokens that no longer work.
pub(crate) async fn remove_expired(conn: &mut PgConnection) -> Result<(), ApiError> {
    let now = strata_db::now();
    sqlx::query(
        "DELETE FROM tokens
         WHERE expires_at <= $1 OR (kind = 'session' AND last_used_at <= $2)",
    )
    .bind(now.to_sqlx())
    .bind((now - SESSION_IDLE).to_sqlx())
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct TokenRow {
    id: Uuid,
    kind: String,
    via_sso: bool,
    stale: bool,
    name: String,
    display_name: String,
    administrator: bool,
    service: bool,
    groups: Vec<String>,
}

async fn identify(pool: &PgPool, token: &str) -> Result<Option<Caller>, ApiError> {
    let now = strata_db::now();
    let row: Option<TokenRow> = sqlx::query_as(
        "SELECT t.id, t.kind, t.via_sso, t.last_used_at < $4 AS stale,
                u.name, u.display_name, u.administrator, u.service,
                ARRAY(SELECT DISTINCT group_name FROM group_members
                      WHERE user_name = u.name ORDER BY group_name) AS groups
         FROM tokens t JOIN users u ON u.name = t.user_name
         WHERE t.hash = $1 AND NOT u.disabled
           AND (t.expires_at IS NULL OR t.expires_at > $2)
           AND (t.kind <> 'session' OR t.last_used_at > $3)",
    )
    .bind(hash_token(token))
    .bind(now.to_sqlx())
    .bind((now - SESSION_IDLE).to_sqlx())
    .bind((now - SignedDuration::from_mins(5)).to_sqlx())
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else { return Ok(None) };
    // Precise enough for the idle limit, without a write per request.
    if row.stale {
        sqlx::query("UPDATE tokens SET last_used_at = $2 WHERE id = $1")
            .bind(row.id)
            .bind(now.to_sqlx())
            .execute(pool)
            .await?;
    }
    Ok(Some(Caller {
        identity: Identity {
            user: row.name,
            display_name: row.display_name,
            groups: row.groups,
            administrator: row.administrator,
            service: row.service,
        },
        via: None,
        token: row.id,
        session: row.kind == "session",
        via_sso: row.via_sso,
    }))
}

/// The person `service` acts for, with the rights they have right now.
///
/// Being an administrator does not count: no step needs it, and an engine
/// that was broken into should not get at accounts.
async fn delegate(
    parts: &Parts,
    pool: &PgPool,
    service: Caller,
    person: &str,
) -> Result<Caller, ApiError> {
    if service.identity.user != WORKFLOW_USER {
        return Err(ApiError::NotAllowed(
            "only the workflow engine acts on behalf of others",
        ));
    }
    let path = parts.extensions.get::<MatchedPath>();
    if !DELEGABLE.iter().any(|(method, route)| {
        parts.method == *method && path.is_some_and(|p| p.as_str() == *route)
    }) {
        return Err(ApiError::NotAllowed(
            "this cannot be done on behalf of others",
        ));
    }
    let run = match parts.headers.get(RUN) {
        None => None,
        Some(value) => Some(
            value
                .to_str()
                .ok()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| ApiError::Invalid(format!("{RUN} must be the ID of a run")))?,
        ),
    };
    let mut conn = pool.acquire().await?;
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE name = $1 AND NOT disabled AND NOT service)",
    )
    .bind(person)
    .fetch_one(&mut *conn)
    .await?;
    if !active {
        return Err(ApiError::PersonUnavailable(person.to_owned()));
    }
    let mut identity = of_user(&mut conn, person).await?;
    identity.administrator = false;
    Ok(Caller {
        identity,
        via: Some(Via {
            service: service.identity.user,
            run,
        }),
        ..service
    })
}

impl FromRequestParts<Arc<AppState>> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let header = |name| parts.headers.get(name).and_then(|v| v.to_str().ok());

        // A token sent on purpose beats a cookie the browser attached.
        let token = if let Some(authorization) = header(AUTHORIZATION) {
            bearer_token(authorization)
        } else {
            let from_cookie = header(COOKIE).and_then(|all| cookie(all, SESSION_COOKIE));
            let fetch_site = parts.headers.get("sec-fetch-site");
            if from_cookie.is_some()
                && !parts.method.is_safe()
                && is_cross_origin(
                    fetch_site.and_then(|v| v.to_str().ok()),
                    header(ORIGIN),
                    header(HOST),
                )
            {
                return Err(ApiError::NotAllowed(
                    "changes must come from Strata's own pages",
                ));
            }
            from_cookie
        };
        let caller = match token {
            Some(token) => identify(&state.pool, token).await?,
            None => None,
        };
        let caller = caller.ok_or(ApiError::Unauthenticated(
            "sign in, or send an API token as 'Authorization: Bearer <token>'",
        ))?;
        match parts.headers.get(ON_BEHALF_OF) {
            None => Ok(caller),
            Some(person) => {
                let person = person.to_str().unwrap_or_default();
                delegate(parts, &state.pool, caller, person).await
            }
        }
    }
}

impl FromRequestParts<Arc<AppState>> for Principal {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let caller = Caller::from_request_parts(parts, state).await?;
        Ok(Principal(caller.actor()))
    }
}

impl FromRequestParts<Arc<AppState>> for Administrator {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let caller = Caller::from_request_parts(parts, state).await?;
        if !caller.identity.administrator {
            return Err(ApiError::NotAllowed("this requires an administrator"));
        }
        Ok(Administrator(caller.actor()))
    }
}

impl FromRequestParts<Arc<AppState>> for Operator {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let caller = Caller::from_request_parts(parts, state).await?;
        if !caller.identity.administrator && !caller.identity.service {
            return Err(ApiError::NotAllowed(
                "this requires an administrator or a Strata service",
            ));
        }
        Ok(Operator(caller.actor()))
    }
}
