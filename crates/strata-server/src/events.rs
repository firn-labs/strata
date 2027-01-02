//! Feed of what happens to documents (WORKFLOW-08).
//!
//! Filing and every applied status transition are appended here with a
//! strictly increasing sequence number. The workflow engine polls
//! `GET /events?after=<last seen seq>` to pick up each event exactly once and
//! match it against its trigger nodes.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use jiff_sqlx::ToSqlx;
use serde::Deserialize;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use strata_common::{
    Actor, DocumentEvent, DocumentEventKind, DocumentEvents, DocumentId, StatusChangedEvent,
};
use strata_db::parse_enum;

use crate::AppState;
use crate::documents::DocumentRecord;
use crate::error::ApiError;
use crate::identity::Operator;

/// Append to the feed what `actor` did with a document.
///
/// Writers take turns until they commit. Without that, a reader could see
/// number 6 before a slower transaction commits number 5 — and, polling
/// with `after=6`, never see 5 at all.
pub(crate) async fn append(
    conn: &mut PgConnection,
    document: &DocumentRecord,
    event: DocumentEventKind,
    actor: &Actor,
) -> Result<(), ApiError> {
    let (kind, from, to) = match event {
        DocumentEventKind::Filed => ("filed", None, None),
        DocumentEventKind::StatusChanged { from, to } => ("status_changed", Some(from), Some(to)),
    };
    sqlx::query("LOCK TABLE document_events IN EXCLUSIVE MODE")
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO document_events
             (seq, document, kind, from_status, to_status, folder, doc_type, caused_by, run, at)
         SELECT COALESCE(MAX(seq), 0) + 1, $1, $2, $3, $4, $5, $6, $7, $8, $9 FROM document_events",
    )
    .bind(document.id.0)
    .bind(kind)
    .bind(from.map(|status| status.to_string()))
    .bind(to.map(|status| status.to_string()))
    .bind(&document.folder)
    .bind(&document.doc_type)
    .bind(&actor.user)
    .bind(actor.via.as_ref().and_then(|via| via.run))
    .bind(document.updated_at.to_sqlx())
    .execute(conn)
    .await?;
    Ok(())
}

fn from_row(row: PgRow) -> Result<DocumentEvent, sqlx::Error> {
    let kind = match row.try_get("kind")? {
        "filed" => DocumentEventKind::Filed,
        _ => DocumentEventKind::StatusChanged {
            from: parse_enum(row.try_get("from_status")?)?,
            to: parse_enum(row.try_get("to_status")?)?,
        },
    };
    Ok(DocumentEvent {
        seq: row.try_get::<i64, _>("seq")?.unsigned_abs(),
        document: DocumentId(row.try_get("document")?),
        kind,
        folder: row.try_get("folder")?,
        doc_type: row.try_get("doc_type")?,
        by: row.try_get("caused_by")?,
        run: row.try_get("run")?,
        at: row.try_get::<jiff_sqlx::Timestamp, _>("at")?.to_jiff(),
    })
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    /// Only return events with a sequence number greater than this.
    #[serde(default)]
    pub after: u64,
    /// Page size, at most 1000.
    pub limit: Option<i64>,
}

async fn load(
    state: &AppState,
    query: EventsQuery,
    kind: Option<&str>,
) -> Result<Vec<DocumentEvent>, ApiError> {
    let events = sqlx::query(
        "SELECT * FROM document_events WHERE seq > $1 AND ($2::text IS NULL OR kind = $2)
         ORDER BY seq LIMIT $3",
    )
    .bind(i64::try_from(query.after).unwrap_or(i64::MAX))
    .bind(kind)
    .bind(query.limit.unwrap_or(1000).clamp(1, 1000))
    .try_map(from_row)
    .fetch_all(&state.pool)
    .await?;
    Ok(events)
}

/// `GET /events?after=<seq>&limit=<n>` — what happened to documents, oldest
/// first, and the number of the newest event.
///
/// The feed covers all documents, so it is not for everyone.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Operator(_): Operator,
    Query(query): Query<EventsQuery>,
) -> Result<Json<DocumentEvents>, ApiError> {
    let events = load(&state, query, None).await?;
    let latest: Option<i64> = sqlx::query_scalar("SELECT MAX(seq) FROM document_events")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(DocumentEvents {
        events,
        latest: latest.unwrap_or(0).unsigned_abs(),
    }))
}

/// `GET /events/status?after=<seq>&limit=<n>` — only changes of status.
pub async fn list_status(
    State(state): State<Arc<AppState>>,
    Operator(_): Operator,
    Query(query): Query<EventsQuery>,
) -> Result<Json<Vec<StatusChangedEvent>>, ApiError> {
    let events = load(&state, query, Some("status_changed")).await?;
    Ok(Json(
        events
            .into_iter()
            .filter_map(|event| match event.kind {
                DocumentEventKind::StatusChanged { from, to } => Some(StatusChangedEvent {
                    seq: event.seq,
                    document: event.document,
                    from,
                    to,
                    by: event.by,
                    at: event.at,
                }),
                DocumentEventKind::Filed => None,
            })
            .collect(),
    ))
}
