//! Who is calling (ACCESS-11).
//!
//! Accounts and sessions belong to the core server. The engine passes the
//! caller's credentials on to it and acts on the answer, so signing in once
//! works for both, and signing out or being disabled takes effect at once.

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::HeaderMap;
use axum::http::header::{AUTHORIZATION, COOKIE, HOST, ORIGIN};
use axum::http::request::Parts;
use strata_common::{Actor, SESSION_COOKIE, cookie, is_cross_origin};

use crate::AppState;
use crate::error::ApiError;

/// The authenticated caller.
pub struct Principal {
    pub actor: Actor,
    pub administrator: bool,
    /// For asking the server something in the caller's name.
    pub credentials: HeaderMap,
}

/// A caller who is an administrator.
pub struct Administrator(pub Principal);

impl FromRequestParts<Arc<AppState>> for Principal {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let missing = ApiError::Unauthenticated(
            "sign in, or send an API token as 'Authorization: Bearer <token>'",
        );
        let header = |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok());

        // The same rules as in the core server: an explicit token wins, and a
        // cookie only counts for changes made from our own pages.
        let name = if parts.headers.contains_key(AUTHORIZATION) {
            AUTHORIZATION
        } else {
            if header(COOKIE.as_str())
                .and_then(|all| cookie(all, SESSION_COOKIE))
                .is_none()
            {
                return Err(missing);
            }
            let cross_origin = is_cross_origin(
                header("sec-fetch-site"),
                header(ORIGIN.as_str()),
                header(HOST.as_str()),
            );
            if cross_origin && !parts.method.is_safe() {
                return Err(ApiError::NotAllowed(
                    "changes must come from Strata's own pages",
                ));
            }
            COOKIE
        };
        let Some(value) = parts.headers.get(&name) else {
            return Err(missing);
        };
        let credentials = HeaderMap::from_iter([(name, value.clone())]);
        let identity = state
            .server
            .identify(credentials.clone())
            .await
            .map_err(|error| {
                tracing::error!(%error, "cannot verify a caller");
                ApiError::ServerUnavailable
            })?
            .ok_or(missing)?;
        Ok(Self {
            administrator: identity.administrator,
            actor: identity.into_actor(),
            credentials,
        })
    }
}

impl FromRequestParts<Arc<AppState>> for Administrator {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let caller = Principal::from_request_parts(parts, state).await?;
        if !caller.administrator {
            return Err(ApiError::NotAllowed("this requires an administrator"));
        }
        Ok(Administrator(caller))
    }
}
