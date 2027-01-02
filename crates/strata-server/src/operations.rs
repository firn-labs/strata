//! How the installation is doing, for administrators (OPS-03, STORE-08).
//!
//! Numbers and states only. Administrators do not see documents just because
//! they are administrators: documents without text are named to those who may
//! view them, and counted for everybody else.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use strata_common::DocumentId;
use uuid::Uuid;

use crate::error::ApiError;
use crate::identity::Administrator;
use crate::{AppState, audit, backup, documents, extraction};

#[derive(Serialize)]
pub struct Operations {
    pub version: &'static str,
    pub database: Database,
    pub storage: Vec<Storage>,
    pub documents: i64,
    /// Missing if the server does not know of any place for them.
    pub backups: Option<BackupState>,
    pub texts: Texts,
    pub mails: Mails,
    pub retention: Retention,
}

#[derive(Serialize)]
pub struct Database {
    /// Of PostgreSQL.
    pub version: String,
    pub bytes: i64,
    /// The newest migration of the server's schema.
    pub migration: Option<i64>,
}

#[derive(Serialize)]
pub struct Storage {
    pub name: String,
    pub files: i64,
    pub bytes: i64,
    /// What still fits, if the backend can tell.
    pub free: Option<u64>,
    /// Whether the backend answers.
    pub available: bool,
}

#[derive(Serialize)]
pub struct BackupState {
    pub directory: String,
    pub schedule: Option<backup::ScheduleView>,
    pub count: usize,
    pub last: Option<LastBackup>,
    /// Why the schedule last did not succeed.
    pub failure: Option<Value>,
    /// The directory itself cannot be read.
    pub unreadable: bool,
}

#[derive(Serialize)]
pub struct LastBackup {
    pub name: String,
    pub created_at: Timestamp,
    pub scheduled: bool,
    pub documents: i64,
    pub bytes: u64,
    pub problems: usize,
}

/// Reading the text of documents, by what became of it.
#[derive(Serialize, sqlx::FromRow)]
pub struct Texts {
    /// Including those being read right now.
    pub waiting: i64,
    pub failed: i64,
    pub empty: i64,
    pub unsupported: i64,
    /// Scans are read as well.
    #[sqlx(skip)]
    pub recognition: bool,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Mails {
    #[sqlx(skip)]
    pub configured: bool,
    pub waiting: i64,
    pub failed: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Retention {
    /// Documents whose deadline has passed and that are still there.
    pub expired: i64,
}

/// `GET /operations`
pub async fn show(
    State(state): State<Arc<AppState>>,
    Administrator(_): Administrator,
) -> Result<Json<Operations>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let (version, bytes): (String, i64) = sqlx::query_as(
        "SELECT current_setting('server_version'), pg_database_size(current_database())",
    )
    .fetch_one(&mut *conn)
    .await?;
    let migration = strata_db::migration_of(&mut conn, crate::SCHEMA).await?;
    let documents = sqlx::query_scalar("SELECT count(*) FROM documents")
        .fetch_one(&mut *conn)
        .await?;
    let stored: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT backend, count(*), sum(size)::bigint FROM blobs GROUP BY backend")
            .fetch_all(&mut *conn)
            .await?;
    let texts = sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FILTER (WHERE outcome = 'pending') AS waiting,
                count(*) FILTER (WHERE outcome = 'failed') AS failed,
                count(*) FILTER (WHERE outcome = 'empty') AS empty,
                count(*) FILTER (WHERE outcome = 'unsupported') AS unsupported
         FROM (SELECT {} AS outcome FROM documents d) AS outcomes",
        extraction::TEXT_OUTCOME
    ));
    let mut texts: Texts = sqlx::query_as(texts).fetch_one(&mut *conn).await?;
    texts.recognition = state.recognizer.is_some();
    let mut mails: Mails = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE mail_at IS NOT NULL) AS waiting,
                count(*) FILTER (WHERE mail_failed) AS failed
         FROM notifications",
    )
    .fetch_one(&mut *conn)
    .await?;
    mails.configured = state.mailer.is_some();
    let retention = sqlx::query_as(
        "SELECT count(*) AS expired FROM documents
         WHERE (retention ->> 'delete_after')::timestamptz <= now()
           AND status IN ('archived', 'deletable')",
    )
    .fetch_one(&mut *conn)
    .await?;
    let failure = backup::failure(&mut conn).await?;
    drop(conn);

    let mut storage = Vec::new();
    for backend in &state.backends {
        let used = stored.iter().find(|(name, ..)| *name == backend.name);
        let free = backend.provider.free_space().await;
        storage.push(Storage {
            name: backend.name.clone(),
            files: used.map_or(0, |(_, files, _)| *files),
            bytes: used.map_or(0, |(_, _, bytes)| *bytes),
            available: free.is_ok(),
            free: free.ok().flatten(),
        });
    }
    let backups = match &state.backups {
        None => None,
        Some(backups) => {
            let listed = backup::list(&backups.dir).await;
            if let Err(error) = &listed {
                tracing::error!(reason = format!("{error:#}"), "cannot list the backups");
            }
            let unreadable = listed.is_err();
            let listed = listed.unwrap_or_default();
            Some(BackupState {
                directory: backups.dir.display().to_string(),
                schedule: backups.schedule.as_ref().map(|schedule| schedule.view()),
                count: listed.len(),
                last: listed.first().map(|backup| LastBackup {
                    name: backup.name(),
                    created_at: backup.manifest.created_at,
                    scheduled: backup.manifest.scheduled,
                    documents: backup.manifest.documents,
                    bytes: backup.manifest.bytes,
                    problems: backup.manifest.problems.len(),
                }),
                failure,
                unreadable,
            })
        }
    };
    Ok(Json(Operations {
        version: env!("CARGO_PKG_VERSION"),
        database: Database {
            version,
            bytes,
            migration,
        },
        storage,
        documents,
        backups,
        texts,
        mails,
        retention,
    }))
}

/// At most this many are named at once.
const MAX_LISTED: i64 = 200;

#[derive(Serialize)]
pub struct Textless {
    pub documents: Vec<TextlessDocument>,
    /// Further ones that the caller may not view, or that are too many.
    pub others: i64,
}

#[derive(Serialize)]
pub struct TextlessDocument {
    pub id: DocumentId,
    pub title: String,
    /// `failed`, `empty`, or `unsupported`.
    pub text: String,
}

/// `GET /operations/texts` — documents that cannot be found by what they say
/// (CAPTURE-07), newest first: those the caller may view.
pub async fn textless(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
) -> Result<Json<Textless>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let query = sqlx::AssertSqlSafe(format!(
        "SELECT id, outcome FROM (
             SELECT d.id, d.updated_at, {} AS outcome FROM documents d) AS outcomes
         WHERE outcome IN ('failed', 'empty', 'unsupported')
         ORDER BY outcome <> 'failed', updated_at DESC, id",
        extraction::TEXT_OUTCOME
    ));
    let found: Vec<(Uuid, String)> = sqlx::query_as(query).fetch_all(&mut *conn).await?;
    let ids: Vec<Uuid> = found.iter().map(|(id, _)| *id).collect();
    let mut titles = documents::visible_titles(&mut conn, &actor, &ids).await?;
    let documents: Vec<TextlessDocument> = found
        .into_iter()
        .filter_map(|(id, text)| {
            let id = DocumentId(id);
            let title = titles.remove(&id)?;
            Some(TextlessDocument { id, title, text })
        })
        .take(MAX_LISTED as usize)
        .collect();
    Ok(Json(Textless {
        others: ids.len() as i64 - documents.len() as i64,
        documents,
    }))
}

#[derive(Serialize)]
pub struct Retried {
    pub retried: u64,
}

/// `POST /operations/texts/retry` — read the documents again where that
/// failed.
pub async fn retry_texts(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
) -> Result<Json<Retried>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let retried = sqlx::query("DELETE FROM text_extractions WHERE outcome = 'failed'")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if retried > 0 {
        let details = json!({ "documents": retried });
        audit::record(&mut tx, &actor, "texts.retried", None, details).await?;
    }
    tx.commit().await?;
    state.new_content.notify_one();
    Ok(Json(Retried { retried }))
}

/// `POST /operations/mails/retry` — send the e-mails that were given up, for
/// example because the mail server had a wrong password.
pub async fn retry_mails(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
) -> Result<Json<Retried>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let retried = sqlx::query(
        "UPDATE notifications SET mail_failed = FALSE, mail_attempts = 0, mail_at = now()
         WHERE mail_failed",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if retried > 0 {
        let details = json!({ "mails": retried });
        audit::record(&mut tx, &actor, "mails.retried", None, details).await?;
    }
    tx.commit().await?;
    state.new_notifications.notify_one();
    Ok(Json(Retried { retried }))
}
