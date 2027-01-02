//! Audit trail (STORE-12): who read or changed what, and when.
//!
//! Entries are written in the same transaction as the change they describe,
//! so neither exists without the other. The table is append-only, enforced
//! by the database. Entries outlive the document they are about.
//!
//! Logging depth follows the classification: changes are always recorded,
//! content downloads for everything that is not public, and looking at a
//! record or its text from `confidential` upwards.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use strata_common::{Actor, Confidentiality, DocumentAction, DocumentId, Via};
use uuid::Uuid;

use crate::AppState;
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::{Administrator, Principal};

/// Who an entry names. Made from an [`Actor`], so that nobody forgets the
/// service that acted for a person.
pub(crate) struct Author<'a> {
    user: &'a str,
    via: Option<&'a Via>,
}

impl<'a> From<&'a Actor> for Author<'a> {
    fn from(actor: &'a Actor) -> Self {
        Self {
            user: &actor.user,
            via: actor.via.as_ref(),
        }
    }
}

impl<'a> Author<'a> {
    /// Where no [`Actor`] is at hand because nobody can be acting for `user`.
    pub fn only(user: &'a str) -> Self {
        Self { user, via: None }
    }
}

/// Append one entry. `subject` is the document or dossier concerned; `None`
/// for installation-wide changes such as policies.
pub(crate) async fn record(
    conn: &mut PgConnection,
    by: impl Into<Author<'_>>,
    action: &'static str,
    subject: Option<Uuid>,
    details: Value,
) -> Result<(), ApiError> {
    let Author { user, via } = by.into();
    sqlx::query(
        "INSERT INTO audit_log (at, actor, action, subject, details, via, run)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(strata_db::now().to_sqlx())
    .bind(user)
    .bind(action)
    .bind(subject)
    .bind(details)
    .bind(via.map(|via| &via.service))
    .bind(via.and_then(|via| via.run))
    .execute(conn)
    .await?;
    Ok(())
}

/// Record a read, if the document's classification calls for it.
pub(crate) async fn record_read(
    conn: &mut PgConnection,
    actor: &Actor,
    action: &'static str,
    document: &DocumentRecord,
    details: Value,
) -> Result<(), ApiError> {
    let threshold = match action {
        "content.read" => Confidentiality::Internal,
        _ => Confidentiality::Confidential,
    };
    if document.classification < threshold {
        return Ok(());
    }
    record(conn, actor, action, Some(document.id.0), details).await
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AuditEntry {
    pub seq: i64,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub at: Timestamp,
    pub actor: String,
    /// The service that acted for them, and as part of which workflow run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<Uuid>,
    pub action: String,
    pub details: Value,
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    /// Only entries with a sequence number greater than this.
    #[serde(default)]
    pub after: i64,
    /// Page size, at most 1000.
    pub limit: Option<i64>,
}

/// `GET /documents/{id}/audit?after=<seq>&limit=<n>` — the document's audit
/// trail, oldest first. Requires `view_audit`.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Vec<AuditEntry>>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    documents::load_authorized(&mut conn, id, DocumentAction::ViewAudit, &actor).await?;
    let entries = sqlx::query_as(
        "SELECT seq, at, actor, via, run, action, details FROM audit_log
         WHERE subject = $1 AND seq > $2 ORDER BY seq LIMIT $3",
    )
    .bind(id.0)
    .bind(query.after)
    .bind(query.limit.unwrap_or(1000).clamp(1, 1000))
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(entries))
}

/// An entry of the installation-wide trail, which says what it is about.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct GlobalEntry {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub entry: AuditEntry,
    /// The document, dossier, or folder concerned, if it is one.
    pub subject: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct GlobalQuery {
    #[serde(default)]
    pub after: i64,
    pub limit: Option<i64>,
    /// Only what this user did.
    pub actor: Option<String>,
    /// Only this action, e.g. `folder.access_set`.
    pub action: Option<String>,
}

/// `GET /audit?after=<seq>&limit=<n>&actor=<user>&action=<action>` — the
/// whole trail, oldest first, for administrators.
pub async fn list_all(
    State(state): State<Arc<AppState>>,
    Administrator(_): Administrator,
    Query(query): Query<GlobalQuery>,
) -> Result<Json<Vec<GlobalEntry>>, ApiError> {
    let entries = sqlx::query_as(
        "SELECT seq, at, actor, via, run, action, details, subject FROM audit_log
         WHERE seq > $1 AND ($2::text IS NULL OR actor = $2)
           AND ($3::text IS NULL OR action = $3)
         ORDER BY seq LIMIT $4",
    )
    .bind(query.after)
    .bind(query.actor)
    .bind(query.action)
    .bind(query.limit.unwrap_or(1000).clamp(1, 1000))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(entries))
}
