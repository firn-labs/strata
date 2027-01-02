//! Telling people what concerns them (PRESERVE-07, WORKFLOW-04).
//!
//! Notifications are kept here, for everybody to read their own, and also
//! sent by e-mail where the operator set that up, see `mail.rs`.
//!
//! A notification never opens a document: its title is only shown to those
//! who may view it at that moment.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use strata_common::{DocumentAction, DocumentId, NewNotification, Trustee};
use uuid::Uuid;

use crate::error::ApiError;
use crate::identity::{Caller, Principal};
use crate::{AppState, access, audit, documents};

/// Longer texts are refused.
const MAX_TEXT: usize = 4000;

/// Store a notification for everybody it is meant for, except disabled
/// accounts and those who already have it. Returns how many that were.
pub(crate) async fn add(
    state: &AppState,
    conn: &mut PgConnection,
    new: &NewNotification,
) -> Result<u64, ApiError> {
    let (mut users, mut groups) = (Vec::new(), Vec::new());
    for trustee in &new.to {
        match trustee {
            Trustee::User(name) => users.push(name),
            Trustee::Group(name) => groups.push(name),
            _ => return Err(ApiError::Invalid("notify users or groups".into())),
        }
    }
    let now = strata_db::now().to_sqlx();
    let added = sqlx::query(
        "INSERT INTO notifications
             (person, key, kind, subject, text, document, task, created_at, mail_at)
         SELECT u.name, $3, $4, $5, $6, $7, $8, $9,
                CASE WHEN $10 AND u.email IS NOT NULL THEN $9 END
         FROM users u
         WHERE NOT u.disabled AND NOT u.service
           AND (u.name = ANY($1) OR EXISTS (
               SELECT 1 FROM group_members m
               WHERE m.user_name = u.name AND m.group_name = ANY($2)))
         ON CONFLICT (person, key) DO NOTHING",
    )
    .bind(&users)
    .bind(&groups)
    .bind(&new.key)
    .bind(json!(new.kind).as_str())
    .bind(&new.subject)
    .bind(&new.text)
    .bind(new.document.map(|document| document.0))
    .bind(new.task)
    .bind(now)
    .bind(state.mailer.is_some())
    .execute(conn)
    .await?
    .rows_affected();
    Ok(added)
}

#[derive(Serialize)]
pub struct Sent {
    /// How many people were newly notified.
    pub notified: u64,
}

/// `POST /notifications` — for administrators, Strata services, and steps of
/// flows. The same `key` reaches nobody twice.
pub async fn send(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Json(new): Json<NewNotification>,
) -> Result<Json<Sent>, ApiError> {
    let identity = &caller.identity;
    if caller.via.is_none() && !identity.administrator && !identity.service {
        return Err(ApiError::NotAllowed(
            "this requires an administrator or a Strata service",
        ));
    }
    if new.text.chars().count() > MAX_TEXT || new.subject.chars().count() > 500 {
        return Err(ApiError::Invalid(format!(
            "a notification has at most {MAX_TEXT} characters"
        )));
    }
    let actor = caller.actor();
    let mut tx = state.pool.begin().await?;
    // A person, and a flow in their name, can only point at what they see.
    if let Some(document) = new.document
        && !identity.service
    {
        documents::load_authorized(&mut tx, document, DocumentAction::View, &actor).await?;
    }
    access::check_trustees(&mut tx, new.to.iter().collect()).await?;
    let notified = add(&state, &mut tx, &new).await?;
    if notified > 0 {
        let details = json!({
            "to": new.to, "kind": new.kind, "subject": new.subject, "notified": notified,
        });
        let subject = new.document.map(|document| document.0);
        audit::record(&mut tx, &actor, "notification.sent", subject, details).await?;
    }
    tx.commit().await?;
    state.new_notifications.notify_one();
    Ok(Json(Sent { notified }))
}

#[derive(Serialize, sqlx::FromRow)]
struct Row {
    id: i64,
    kind: String,
    subject: String,
    text: String,
    #[serde(skip)]
    document: Option<Uuid>,
    task: Option<Uuid>,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    created_at: Timestamp,
    read: bool,
}

#[derive(Serialize)]
struct Document {
    id: Uuid,
    title: String,
}

#[derive(Serialize)]
pub struct Notification {
    #[serde(flatten)]
    row: Row,
    /// Missing if the reader may not view it, or it is gone.
    document: Option<Document>,
}

#[derive(Serialize)]
pub struct Notifications {
    /// Of all, not only of those listed here.
    pub unread: i64,
    pub notifications: Vec<Notification>,
}

#[derive(Deserialize)]
pub struct ListQuery {
    /// Default 50, at most 200; 0 just tells how many are unread.
    pub limit: Option<i64>,
    /// Only those before this one, for the next page.
    pub before: Option<i64>,
    #[serde(default)]
    pub unread: bool,
}

/// `GET /notifications` — the caller's own, newest first.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Query(query): Query<ListQuery>,
) -> Result<Json<Notifications>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let unread = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE person = $1 AND read_at IS NULL",
    )
    .bind(&actor.user)
    .fetch_one(&mut *conn)
    .await?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, kind, subject, text, document, task, created_at,
                read_at IS NOT NULL AS read
         FROM notifications
         WHERE person = $1 AND ($2::bigint IS NULL OR id < $2) AND (read_at IS NULL OR NOT $3)
         ORDER BY id DESC LIMIT $4",
    )
    .bind(&actor.user)
    .bind(query.before)
    .bind(query.unread)
    .bind(query.limit.unwrap_or(50).clamp(0, 200))
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().filter_map(|row| row.document).collect();
    let titles: HashMap<DocumentId, String> = match ids.is_empty() {
        true => HashMap::new(),
        false => documents::visible_titles(&mut conn, &actor, &ids).await?,
    };
    let notifications = rows
        .into_iter()
        .map(|row| Notification {
            document: row.document.and_then(|id| {
                let title = titles.get(&DocumentId(id))?.clone();
                Some(Document { id, title })
            }),
            row,
        })
        .collect();
    Ok(Json(Notifications {
        unread,
        notifications,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkRead {
    /// Just this one…
    pub id: Option<i64>,
    /// …or this one and all before it, but none that arrived since.
    pub up_to: Option<i64>,
}

/// `POST /notifications/read` — mark one or several of the caller's own.
pub async fn mark_read(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Json(body): Json<MarkRead>,
) -> Result<StatusCode, ApiError> {
    sqlx::query(
        "UPDATE notifications SET read_at = $4
         WHERE person = $1 AND read_at IS NULL AND (id = $2 OR id <= $3)",
    )
    .bind(&actor.user)
    .bind(body.id)
    .bind(body.up_to)
    .bind(strata_db::now().to_sqlx())
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
