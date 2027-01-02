//! Connections to other systems (WORKFLOW-09).
//!
//! Flows cannot call just any address. An administrator sets up a connection
//! first: where it leads, who may use it in flows, and the secrets Strata
//! identifies itself with there. Flows only know its name. A secret can thus
//! never be sent to another host, nor end up in a flow's definition.
//!
//! The server makes the calls, not the workflow engine, so that neither the
//! secrets nor the key they are encrypted with leave it.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{Call, CallAnswer, DocumentAction, Trustee};

use crate::error::ApiError;
use crate::identity::{Administrator, Caller};
use crate::{AppState, access, audit, documents, outbound};

/// More of an answer is not read.
const MAX_ANSWER: usize = 1024 * 1024;

const MAX_SECRET: usize = 8 * 1024;

/// Values by lower-case header name.
type Secrets = BTreeMap<String, String>;

#[derive(Debug, Serialize)]
pub struct Connection {
    pub name: String,
    /// Where it leads; paths in flows continue it.
    pub url: String,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// What only administrators see.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Settings {
    pub private_network: bool,
    #[sqlx(json)]
    pub access: Vec<Trustee>,
    /// The names of the secret headers, never their values.
    pub secrets: Vec<String>,
    pub changed_by: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub changed_at: Timestamp,
}

#[derive(sqlx::FromRow)]
struct Row {
    name: String,
    url: String,
    #[sqlx(flatten)]
    settings: Settings,
    sealed: Vec<u8>,
}

impl Row {
    fn into_view(self, administrator: bool) -> Connection {
        Connection {
            name: self.name,
            url: self.url,
            settings: administrator.then_some(self.settings),
        }
    }

    fn secrets(&self, state: &AppState) -> Result<Secrets, ApiError> {
        let context = purpose(&self.name, &self.url);
        let plain = state.operator_key.unseal(&context, &self.sealed);
        plain
            .ok()
            .and_then(|plain| serde_json::from_slice(&plain).ok())
            .ok_or_else(|| {
                tracing::error!(connection = self.name, "cannot decrypt the secrets");
                ApiError::Internal
            })
    }
}

/// Ties secrets to the host they are for: even somebody who can change the
/// database cannot have them sent elsewhere.
fn purpose(name: &str, url: &str) -> String {
    format!("connection {name} {}", origin(url))
}

fn origin(url: &str) -> String {
    Url::parse(url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default()
}

fn missing(name: &str) -> ApiError {
    ApiError::NotFound(format!("there is no connection '{name}'"))
}

async fn find(conn: &mut PgConnection, name: &str) -> Result<Option<Row>, ApiError> {
    Ok(sqlx::query_as("SELECT * FROM connections WHERE name = $1")
        .bind(name)
        .fetch_optional(conn)
        .await?)
}

/// `GET /connections` — all of them for administrators, for everybody else
/// those their flows may use.
pub async fn list(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<Json<Vec<Connection>>, ApiError> {
    let rows: Vec<Row> = sqlx::query_as("SELECT * FROM connections ORDER BY name")
        .fetch_all(&state.pool)
        .await?;
    let administrator = caller.identity.administrator;
    let actor = caller.actor();
    Ok(Json(
        rows.into_iter()
            .filter(|row| administrator || actor.matches_any(&row.settings.access, false))
            .map(|row| row.into_view(administrator))
            .collect(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetConnection {
    pub url: String,
    #[serde(default)]
    pub private_network: bool,
    pub access: Vec<Trustee>,
    /// Headers to add or replace; `null` removes one. Others stay, unless
    /// the connection now leads to another host.
    #[serde(default)]
    pub secrets: BTreeMap<String, Option<String>>,
}

/// `PUT /connections/{name}` — set up or change a connection.
pub async fn set(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
    Json(body): Json<SetConnection>,
) -> Result<Json<Connection>, ApiError> {
    let well_formed = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
    if !well_formed {
        return Err(ApiError::Invalid(
            "a connection's name has 1 to 64 characters: a-z, 0-9, '_', '-'".into(),
        ));
    }
    let url = base_url(&body.url, body.private_network)?;
    if body
        .access
        .iter()
        .any(|who| matches!(who, Trustee::Owner | Trustee::Manager))
    {
        return Err(ApiError::Invalid("name users, groups, or anyone".into()));
    }

    let mut tx = state.pool.begin().await?;
    // Also while there is no row to lock yet.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('strata_server.connections'))")
        .execute(&mut *tx)
        .await?;
    access::check_trustees(&mut tx, body.access.iter().collect()).await?;
    let before = find(&mut tx, &name).await?;
    let mut secrets = match &before {
        Some(before) if origin(&before.url) == origin(&url) => before.secrets(&state)?,
        _ => Secrets::new(),
    };
    let mut changed = Vec::new();
    for (header, value) in body.secrets {
        let header = header.trim().to_ascii_lowercase();
        check_header(&header)?;
        match value {
            Some(value) => {
                let fits = (1..=MAX_SECRET).contains(&value.len());
                if !fits || HeaderValue::from_str(&value).is_err() {
                    return Err(ApiError::Invalid(format!(
                        "the value of '{header}' cannot be sent as a header"
                    )));
                }
                secrets.insert(header.clone(), value);
            }
            None => drop(secrets.remove(&header)),
        }
        changed.push(header);
    }
    let names: Vec<&String> = secrets.keys().collect();
    let sealed = serde_json::to_vec(&secrets)
        .map_err(std::io::Error::other)
        .and_then(|plain| state.operator_key.seal(&purpose(&name, &url), &plain))
        .map_err(|_| ApiError::Internal)?;
    sqlx::query(
        "INSERT INTO connections
             (name, url, private_network, access, secrets, sealed, changed_by, changed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (name) DO UPDATE SET url = EXCLUDED.url,
             private_network = EXCLUDED.private_network, access = EXCLUDED.access,
             secrets = EXCLUDED.secrets, sealed = EXCLUDED.sealed,
             changed_by = EXCLUDED.changed_by, changed_at = EXCLUDED.changed_at",
    )
    .bind(&name)
    .bind(&url)
    .bind(body.private_network)
    .bind(Jsonb(&body.access))
    .bind(&names)
    .bind(sealed)
    .bind(&actor.user)
    .bind(strata_db::now().to_sqlx())
    .execute(&mut *tx)
    .await?;
    let details = json!({
        "connection": name,
        "url": url,
        "private_network": body.private_network,
        "access": body.access,
        "secrets": names,
        "secrets_changed": changed,
    });
    audit::record(&mut tx, &actor, "connection.set", None, details).await?;
    let row = find(&mut tx, &name).await?.ok_or_else(|| missing(&name))?;
    tx.commit().await?;
    Ok(Json(row.into_view(true)))
}

/// The address in the form it is stored in, without a slash at its end.
fn base_url(text: &str, private: bool) -> Result<String, ApiError> {
    let invalid = |reason: &str| ApiError::Invalid(format!("'{text}' is not possible: {reason}"));
    let url = Url::parse(text.trim()).map_err(|error| invalid(&error.to_string()))?;
    outbound::check_url(&url, private).map_err(invalid)?;
    if url.query().is_some() || url.fragment().is_some() {
        return Err(invalid("leave out everything from '?' or '#'"));
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// Headers that say who we are are what secrets are for; those that govern
/// the transfer are not ours to set.
fn check_header(name: &str) -> Result<(), ApiError> {
    let reserved = [
        "connection",
        "content-encoding",
        "content-length",
        "content-type",
        "expect",
        "host",
        "idempotency-key",
        "keep-alive",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
    ];
    if HeaderName::from_bytes(name.as_bytes()).is_err() || reserved.contains(&name) {
        return Err(ApiError::Invalid(format!(
            "'{name}' cannot be a secret header"
        )));
    }
    Ok(())
}

/// `DELETE /connections/{name}` — flows that use it fail from now on.
pub async fn delete(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let deleted = sqlx::query("DELETE FROM connections WHERE name = $1")
        .bind(&name)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if deleted == 0 {
        return Err(missing(&name));
    }
    let details = json!({ "connection": name });
    audit::record(&mut tx, &actor, "connection.deleted", None, details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /calls` — call another system as a step of a flow, with the rights
/// of the person responsible for it. Whatever the system answers is a
/// success here; `502` if it cannot be reached.
pub async fn call(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Json(call): Json<Call>,
) -> Result<Json<CallAnswer>, ApiError> {
    if caller.via.is_none() {
        return Err(ApiError::NotAllowed("only flows call other systems"));
    }
    let actor = caller.actor();
    let mut tx = state.pool.begin().await?;
    if let Some(document) = call.document {
        documents::load_authorized(&mut tx, document, DocumentAction::View, &actor).await?;
    }
    let connection = find(&mut tx, &call.connection)
        .await?
        .filter(|found| actor.matches_any(&found.settings.access, false))
        .ok_or_else(|| {
            ApiError::Invalid(format!(
                "there is no connection '{}', or {} may not use it",
                call.connection, actor.user
            ))
        })?;
    let private = connection.settings.private_network;
    let url = target(&connection.url, &call.path)?;
    outbound::check_url(&url, private).map_err(|reason| ApiError::Invalid(reason.into()))?;
    let secrets = connection.secrets(&state)?;
    // Before the call: what may have happened has to be on record.
    let details = json!({ "connection": connection.name, "method": call.method.name() });
    let subject = call.document.map(|document| document.0);
    audit::record(&mut tx, &actor, "connection.called", subject, details).await?;
    tx.commit().await?;

    let client = state.outbound(private)?;
    let method = call.method.name().parse().map_err(|_| ApiError::Internal)?;
    let mut request = client
        .request(method, url)
        .header("idempotency-key", &call.key);
    if let Some(body) = &call.body {
        request = request.json(body);
    }
    for (name, value) in &secrets {
        let mut value = HeaderValue::from_str(value).map_err(|_| ApiError::Internal)?;
        value.set_sensitive(true);
        request = request.header(name, value);
    }
    answer(request, &connection.name, &secrets).await.map(Json)
}

/// The address to call: always on the connection's host, and below its path.
fn target(base: &str, path: &str) -> Result<Url, ApiError> {
    let invalid = || ApiError::Invalid(format!("'{path}' is not a path for this connection"));
    if !(path.is_empty() || path.starts_with(['/', '?'])) || path.contains(['\\', '#']) {
        return Err(invalid());
    }
    let base_url = Url::parse(base).map_err(|_| ApiError::Internal)?;
    let url = Url::parse(&format!("{base}{path}")).map_err(|_| invalid())?;
    // Parsing has resolved every "..", also in disguise.
    let prefix = base_url.path().trim_end_matches('/');
    let below = url
        .path()
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if url.origin() != base_url.origin() || !below {
        return Err(invalid());
    }
    Ok(url)
}

async fn answer(
    request: reqwest::RequestBuilder,
    connection: &str,
    secrets: &Secrets,
) -> Result<CallAnswer, ApiError> {
    let failed = |error: reqwest::Error| {
        if outbound::is_not_permitted(&error) {
            return ApiError::Invalid(format!(
                "connection '{connection}' leads to an address that is not permitted"
            ));
        }
        // Without the URL, which may say something about a document.
        let error = error.without_url();
        tracing::warn!(connection, ?error, "a call to another system failed");
        ApiError::Unreachable(connection.to_owned())
    };
    let mut response = request.send().await.map_err(failed)?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if bytes.len() + chunk.len() > MAX_ANSWER {
            return Err(ApiError::Invalid(format!(
                "the answer of '{connection}' is larger than 1 MB"
            )));
        }
        bytes.extend_from_slice(&chunk);
    }
    let mut body = serde_json::from_slice(&bytes).unwrap_or_default();
    conceal(&mut body, secrets);
    Ok(CallAnswer { status, body })
}

/// Some systems repeat in their answer what they were sent. Flows keep parts
/// of answers, where others can read them.
fn conceal(body: &mut Value, secrets: &Secrets) {
    match body {
        Value::String(text) => {
            for secret in secrets.values() {
                // Also without the scheme in "Bearer abc".
                let parts = [
                    Some(secret.as_str()),
                    secret.split_once(' ').map(|(_, s)| s),
                ];
                for part in parts.into_iter().flatten().filter(|part| part.len() >= 4) {
                    if text.contains(part) {
                        *text = text.replace(part, "…");
                    }
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| conceal(item, secrets)),
        Value::Object(fields) => fields.values_mut().for_each(|item| conceal(item, secrets)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cannot_leave_the_connection() {
        let base = "https://erp.example/api/v1";
        let url = |path| target(base, path).map(|url| url.to_string());
        assert_eq!(
            url("/a/b?c=d").unwrap(),
            "https://erp.example/api/v1/a/b?c=d"
        );
        assert_eq!(url("").unwrap(), "https://erp.example/api/v1");
        for path in [
            "a",
            "@evil.example/",
            ".evil.example/",
            ":8443/",
            "0/",
            "/../../admin",
            "/../v10",
            "/%2e%2e/%2E%2e/admin",
            "/..\\..\\admin",
            "/#x",
        ] {
            assert!(url(path).is_err(), "{path}");
        }
        assert!(target("https://erp.example", "@evil.example/").is_err());
        assert_eq!(
            target("https://erp.example", "//evil.example/")
                .unwrap()
                .host_str(),
            Some("erp.example")
        );
    }

    #[test]
    fn secrets_are_removed_from_answers() {
        let secrets = Secrets::from([("authorization".into(), "Bearer geheim123".into())]);
        let mut body = json!({ "you": ["sent Bearer geheim123", { "token": "geheim123" }, 7] });
        conceal(&mut body, &secrets);
        assert!(!body.to_string().contains("geheim"), "{body}");
        assert_eq!(body["you"][2], 7);
    }
}
