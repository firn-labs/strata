//! Status-change event feed (WORKFLOW-08).
//!
//! Every applied status transition is appended here with a strictly
//! increasing sequence number. The workflow engine polls
//! `GET /events/status?after=<last seen seq>` to pick up new events exactly
//! once and match them against its trigger nodes; other consumers (audit
//! tooling, the frontend) can read the same feed.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use jiff_sqlx::ToSqlx;
use serde::Deserialize;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use strata_common::{DocumentId, StatusChange, StatusChangedEvent};
use strata_db::parse_enum;

use crate::AppState;
use crate::error::ApiError;
use crate::identity::Operator;

/// Append a transition to the feed.
///
/// Writers take turns until they commit. Without that, a reader could see
/// number 6 before a slower transaction commits number 5 — and, polling
/// with `after=6`, never see 5 at all.
pub(crate) async fn append(
    conn: &mut PgConnection,
    document: DocumentId,
    change: &StatusChange,
) -> Result<(), ApiError> {
    sqlx::query("LOCK TABLE status_events IN EXCLUSIVE MODE")
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO status_events (seq, document, from_status, to_status, changed_by, changed_at)
         SELECT COALESCE(MAX(seq), 0) + 1, $1, $2, $3, $4, $5 FROM status_events",
    )
    .bind(document.0)
    .bind(change.from.to_string())
    .bind(change.to.to_string())
    .bind(&change.by)
    .bind(change.at.to_sqlx())
    .execute(conn)
    .await?;
    Ok(())
}

fn from_row(row: PgRow) -> Result<StatusChangedEvent, sqlx::Error> {
    Ok(StatusChangedEvent {
        seq: row.try_get::<i64, _>("seq")?.unsigned_abs(),
        document: DocumentId(row.try_get("document")?),
        from: parse_enum(row.try_get("from_status")?)?,
        to: parse_enum(row.try_get("to_status")?)?,
        by: row.try_get("changed_by")?,
        at: row
            .try_get::<jiff_sqlx::Timestamp, _>("changed_at")?
            .to_jiff(),
    })
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    /// Only return events with a sequence number greater than this.
    #[serde(default)]
    pub after: u64,
}

/// `GET /events/status?after=<seq>` — status-change events, oldest first.
///
/// The feed covers all documents, so it is not for everyone.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Operator(_): Operator,
    Query(query): Query<EventsQuery>,
) -> Result<Json<Vec<StatusChangedEvent>>, ApiError> {
    let events = sqlx::query("SELECT * FROM status_events WHERE seq > $1 ORDER BY seq")
        .bind(i64::try_from(query.after).unwrap_or(i64::MAX))
        .try_map(from_row)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(events))
}
