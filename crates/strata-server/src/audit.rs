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
use strata_common::{Confidentiality, DocumentAction, DocumentId};
use uuid::Uuid;

use crate::AppState;
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::Principal;

/// Append one entry. `subject` is the document or dossier concerned; `None`
/// for installation-wide changes such as policies.
pub(crate) async fn record(
    conn: &mut PgConnection,
    actor: &str,
    action: &'static str,
    subject: Option<Uuid>,
    details: Value,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO audit_log (at, actor, action, subject, details) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(strata_db::now().to_sqlx())
    .bind(actor)
    .bind(action)
    .bind(subject)
    .bind(details)
    .execute(conn)
    .await?;
    Ok(())
}

/// Record a read, if the document's classification calls for it.
pub(crate) async fn record_read(
    conn: &mut PgConnection,
    actor: &str,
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
        "SELECT seq, at, actor, action, details FROM audit_log
         WHERE subject = $1 AND seq > $2 ORDER BY seq LIMIT $3",
    )
    .bind(id.0)
    .bind(query.after)
    .bind(query.limit.unwrap_or(1000).clamp(1, 1000))
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(entries))
}
