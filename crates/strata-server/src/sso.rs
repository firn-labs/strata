//! Optional single sign-on through an OpenID Connect provider (ACCESS-11).
//!
//! Authorization code flow with PKCE. The provider says who somebody is and
//! which groups they are in; everything else, such as who is an
//! administrator, stays in Strata. A provider account is recognized by
//! issuer and subject, never by its name: names can be reassigned there.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::http::header::{ACCEPT, COOKIE, SET_COOKIE};
use axum::response::{IntoResponse, Redirect, Response};
use jiff::SignedDuration;
use openidconnect::core::{
    CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
    CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreProviderMetadata,
    CoreResponseType, CoreRevocableToken, CoreRevocationErrorResponse,
    CoreTokenIntrospectionResponse, CoreTokenType,
};
use openidconnect::{
    AdditionalClaims, AuthenticationFlow, AuthorizationCode, Client, ClientId, ClientSecret,
    CsrfToken, EmptyExtraTokenFields, EndpointMaybeSet, EndpointNotSet, EndpointSet, IdTokenFields,
    IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use strata_common::cookie;

use crate::error::ApiError;
use crate::{AppState, accounts, audit, login, mail};

/// Remembers a sign-in in progress, in the browser that started it.
const FLOW_COOKIE: &str = "strata_sso";
const FLOW_LIFETIME: SignedDuration = SignedDuration::from_mins(10);

/// The identity provider to use.
#[derive(Clone)]
pub struct SsoConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    /// Requested in addition to `openid`.
    pub scopes: Vec<String>,
    /// The ID token claim that lists the user's groups.
    pub groups_claim: String,
    /// Create an account at the first sign-in. Otherwise an administrator
    /// has to create it and set its `sso_subject`.
    pub create_accounts: bool,
}

/// Claims beyond the standard ones, for reading the groups.
#[derive(Debug, Serialize, Deserialize)]
struct OtherClaims(BTreeMap<String, Value>);
impl AdditionalClaims for OtherClaims {}

type Provider = Client<
    OtherClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    StandardTokenResponse<
        IdTokenFields<
            OtherClaims,
            EmptyExtraTokenFields,
            CoreGenderClaim,
            CoreJweContentEncryptionAlgorithm,
            CoreJwsSigningAlgorithm,
        >,
        CoreTokenType,
    >,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// The reason goes to the log: it may contain details of the provider.
fn failed(step: &'static str, error: impl std::error::Error) -> ApiError {
    let mut reason = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        reason = format!("{reason}: {cause}");
        source = cause.source();
    }
    tracing::error!(step, reason, "single sign-on failed");
    ApiError::Sso(step)
}

fn http_client() -> Result<reqwest::Client, ApiError> {
    reqwest::Client::builder()
        // The provider is configured; it has no business sending us elsewhere.
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| failed("cannot reach the identity provider", error))
}

/// Ask the provider for its endpoints and current keys. Done for each
/// sign-in: they are rare, and this way key changes never need a restart.
async fn discover(
    state: &AppState,
    config: &SsoConfig,
    http: &reqwest::Client,
) -> Result<Provider, ApiError> {
    let misconfigured = "the identity provider is not configured correctly";
    let issuer =
        IssuerUrl::new(config.issuer.clone()).map_err(|error| failed(misconfigured, error))?;
    let metadata = CoreProviderMetadata::discover_async(issuer, http)
        .await
        .map_err(|error| failed("cannot reach the identity provider", error))?;
    let redirect = RedirectUrl::new(format!("{}/api/auth/sso/callback", state.public_url))
        .map_err(|error| failed(misconfigured, error))?;
    Ok(Client::from_provider_metadata(
        metadata,
        ClientId::new(config.client_id.clone()),
        Some(ClientSecret::new(config.client_secret.clone())),
    )
    .set_redirect_uri(redirect))
}

fn config(state: &AppState) -> Result<&SsoConfig, ApiError> {
    state.sso.as_ref().ok_or_else(|| {
        ApiError::NotFound("single sign-on is not configured on this installation".into())
    })
}

/// `GET /auth/sso` — send the browser to the identity provider.
pub async fn start(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let answer = begin(&state).await;
    for_browser(&state, &headers, answer)
}

/// A person whose sign-in failed gets back to the sign-in page, which says
/// so, rather than being left with a JSON error. The reason is in the log.
fn for_browser(
    state: &AppState,
    headers: &HeaderMap,
    answer: Result<Response, ApiError>,
) -> Result<Response, ApiError> {
    let wants_page = headers
        .get(ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|accept| accept.contains("text/html"));
    match answer {
        Err(error) if wants_page => {
            tracing::warn!(%error, "a single sign-on attempt failed");
            let page = format!("{}/sign-in?sso=failed", state.public_url);
            Ok(Redirect::to(&page).into_response())
        }
        answer => answer,
    }
}

async fn begin(state: &AppState) -> Result<Response, ApiError> {
    let config = config(state)?;
    let provider = discover(state, config, &http_client()?).await?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, csrf, nonce) = provider
        .authorize_url(
            AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scopes(config.scopes.iter().cloned().map(Scope::new))
        .set_pkce_challenge(challenge)
        .url();
    // All three are URL-safe text without dots.
    let flow = [csrf.secret(), nonce.secret(), verifier.secret()]
        .map(String::as_str)
        .join(".");
    let headers = login::set_cookie(&state.cookie(FLOW_COOKIE, &flow, FLOW_LIFETIME));
    Ok((headers, Redirect::to(url.as_str())).into_response())
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// `GET /auth/sso/callback` — the browser is back: verify who it is, open a
/// session, and continue to the start page.
pub async fn finish(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(callback): Query<Callback>,
) -> Result<Response, ApiError> {
    let answer = complete(&state, &headers, callback).await;
    for_browser(&state, &headers, answer)
}

async fn complete(
    state: &AppState,
    headers: &HeaderMap,
    callback: Callback,
) -> Result<Response, ApiError> {
    let config = config(state)?;
    let flow = headers
        .get(COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|all| cookie(all, FLOW_COOKIE))
        .map(|flow| flow.split('.').collect::<Vec<_>>());
    let Some([csrf, nonce, verifier]) = flow.as_deref() else {
        return Err(ApiError::Sso(
            "this sign-in has expired; please start again",
        ));
    };
    if callback.state.as_deref() != Some(csrf) {
        return Err(ApiError::Sso(
            "this sign-in was started elsewhere; please start again",
        ));
    }
    if let Some(error) = callback.error {
        tracing::warn!(error, "the identity provider refused a sign-in");
        return Err(ApiError::Sso("the identity provider refused the sign-in"));
    }
    let code = callback
        .code
        .ok_or(ApiError::Sso("the identity provider sent no code"))?;

    let http = http_client()?;
    let provider = discover(state, config, &http).await?;
    let rejected = "the identity provider's answer was not accepted";
    let response = provider
        .exchange_code(AuthorizationCode::new(code))
        .map_err(|error| failed(rejected, error))?
        .set_pkce_verifier(PkceCodeVerifier::new((*verifier).to_owned()))
        .request_async(&http)
        .await
        .map_err(|error| failed(rejected, error))?;
    let id_token = response.id_token().ok_or(ApiError::Sso(rejected))?;
    // Checks signature, issuer, audience, expiry, and nonce.
    let claims = id_token
        .claims(
            &provider.id_token_verifier(),
            &Nonce::new((*nonce).to_owned()),
        )
        .map_err(|error| failed(rejected, error))?;

    let name = claims
        .preferred_username()
        .map(|name| name.as_str())
        .or(claims.email().map(|email| email.as_str()));
    let display_name = claims
        .name()
        .and_then(|name| name.get(None))
        .map(|name| name.as_str());
    let email = claims
        .email()
        .filter(|_| claims.email_verified() != Some(false))
        .map(|email| email.as_str())
        .filter(|email| mail::check_address(email).is_ok());
    let groups = claims.additional_claims().0.get(&config.groups_claim);
    let person = Person {
        issuer: &config.issuer,
        subject: claims.subject().as_str(),
        name,
        display_name,
        email,
        groups: group_names(groups),
    };

    let mut tx = state.pool.begin().await?;
    let user = account_for(&mut tx, config, person).await?;
    let (mut headers, _) = login::start_session(state, &mut tx, &user, true).await?;
    tx.commit().await?;
    let done = login::set_cookie(&state.cookie(FLOW_COOKIE, "", SignedDuration::ZERO));
    for value in done.get_all(SET_COOKIE) {
        headers.append(SET_COOKIE, value.clone());
    }
    let home = format!("{}/", state.public_url);
    Ok((headers, Redirect::to(&home)).into_response())
}

/// Providers send a list, or plain text for a single group.
fn group_names(claim: Option<&Value>) -> BTreeSet<String> {
    match claim {
        Some(Value::String(name)) => BTreeSet::from([name.clone()]),
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => BTreeSet::new(),
    }
}

struct Person<'a> {
    issuer: &'a str,
    subject: &'a str,
    name: Option<&'a str>,
    display_name: Option<&'a str>,
    email: Option<&'a str>,
    groups: BTreeSet<String>,
}

/// The account linked to a provider account; created if that is allowed.
async fn account_for(
    conn: &mut PgConnection,
    config: &SsoConfig,
    person: Person<'_>,
) -> Result<String, ApiError> {
    let linked: Option<(String, bool)> = sqlx::query_as(
        "SELECT name, disabled FROM users WHERE sso_issuer = $1 AND sso_subject = $2",
    )
    .bind(person.issuer)
    .bind(person.subject)
    .fetch_optional(&mut *conn)
    .await?;
    let user = match linked {
        Some((_, true)) => return Err(ApiError::Sso("this account is disabled in Strata")),
        Some((name, false)) => name,
        None if !config.create_accounts => {
            tracing::warn!(subject = person.subject, "sign-in without a linked account");
            return Err(ApiError::Sso(
                "you have no account in Strata yet; an administrator can create one",
            ));
        }
        None => {
            let name = person
                .name
                .ok_or(ApiError::Sso("the identity provider sent no user name"))?
                .to_lowercase();
            // An existing account of this name is not taken over: whoever
            // controls names at the provider would control accounts here.
            let new = accounts::NewUser {
                name: &name,
                display_name: person.display_name.unwrap_or(&name),
                email: person.email,
                password_hash: None,
                administrator: false,
                sso: Some((person.issuer, person.subject)),
            };
            match accounts::insert(&mut *conn, new).await {
                Err(ApiError::Conflict(_)) => {
                    tracing::warn!(user = name, subject = person.subject, "user name is taken");
                    return Err(ApiError::Sso(
                        "your user name is taken in Strata; \
                         an administrator can link the account to you",
                    ));
                }
                other => other?,
            }
            let details = json!({ "user": name, "sso_subject": person.subject });
            audit::record(
                &mut *conn,
                audit::Author::only(&name),
                "user.created",
                None,
                details,
            )
            .await?;
            name
        }
    };
    // An address somebody entered here stays.
    sqlx::query("UPDATE users SET email = COALESCE(email, $2) WHERE name = $1")
        .bind(&user)
        .bind(person.email)
        .execute(&mut *conn)
        .await?;
    accounts::sync_sso_groups(conn, &user, &person.groups).await?;
    Ok(user)
}
