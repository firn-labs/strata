//! Who is calling (ACCESS-11).
//!
//! Accounts and sessions belong to the core server. The engine passes the
//! caller's credentials on to it and acts on the answer, so signing in once
//! works for both, and signing out or being disabled takes effect at once.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, COOKIE, HOST, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use strata_common::{Actor, Identity, SESSION_COOKIE, cookie, is_cross_origin};

use crate::AppState;
use crate::error::ApiError;

/// The engine's connection to the core server.
pub(crate) struct Server {
    http: reqwest::Client,
    url: String,
}

impl Server {
    pub fn new(url: &str) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()?,
            url: url.trim_end_matches('/').to_owned(),
        })
    }

    /// Whom `credentials` belong to, or `None` if they are not valid.
    pub async fn identify(
        &self,
        credentials: HeaderMap,
    ) -> Result<Option<Identity>, reqwest::Error> {
        let response = self
            .http
            .get(format!("{}/auth/me", self.url))
            .headers(credentials)
            .send()
            .await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        response.error_for_status()?.json().await.map(Some)
    }

    pub async fn identify_token(&self, token: &str) -> Result<Option<Identity>, reqwest::Error> {
        // Not a valid header value means not a valid token either.
        let Ok(value) = HeaderValue::from_str(&format!("Bearer {token}")) else {
            return Ok(None);
        };
        self.identify(HeaderMap::from_iter([(AUTHORIZATION, value)]))
            .await
    }
}

/// The authenticated caller.
pub struct Principal(pub Actor);

/// A caller who is an administrator.
pub struct Administrator;

async fn identify(parts: &Parts, state: &AppState) -> Result<Identity, ApiError> {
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
    state
        .server
        .identify(HeaderMap::from_iter([(name, value.clone())]))
        .await
        .map_err(|error| {
            tracing::error!(%error, "cannot verify a caller");
            ApiError::ServerUnavailable
        })?
        .ok_or(missing)
}

impl FromRequestParts<Arc<AppState>> for Principal {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        Ok(Principal(identify(parts, state).await?.into_actor()))
    }
}

impl FromRequestParts<Arc<AppState>> for Administrator {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let identity = identify(parts, state).await?;
        if !identity.administrator {
            return Err(ApiError::NotAllowed("this requires an administrator"));
        }
        Ok(Administrator)
    }
}
