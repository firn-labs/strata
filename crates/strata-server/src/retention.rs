//! The retention and deletion engine (PRESERVE-06, PRESERVE-07, PRESERVE-08).
//!
//! Deadlines: a document's deletion deadline is set explicitly here (only at
//! or after archive time — `PUT /documents/{id}/retention`) or derived from
//! the retention plan when the document is archived (see
//! `documents::change_status`). The plan itself is administered via
//! `GET`/`PUT /retention/plan`, mirroring the status policy: plain data,
//! reviewable when legal requirements change.
//!
//! Every hour, the server itself looks for deadlines that have passed and
//! tells the responsible persons (`check_deadlines`). That never deletes
//! anything, whatever the plan says.
//!
//! Deletion: `DELETE /documents/{id}` is blocked while the deadline lies in
//! the future. Expired deadlines are acted on by `POST /retention/sweep` —
//! deliberately an API call rather than a built-in timer, so the workflow
//! engine (or a cron) drives it and every run is observable and testable.
//! Per document class the sweep either deletes automatically or notifies the
//! responsible person (PRESERVE-07); without a plan rule it never destroys
//! anything on its own. Every deletion issues a certificate into the
//! queryable deletion history (PRESERVE-08).

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{
    Actor, CertificateId, DeletionCertificate, DeletionTrigger, DocumentAction, DocumentId,
    DocumentStatus, ExpiryAction, NewNotification, NotificationKind, RetentionDeadline,
    RetentionNotification, RetentionPlan, RetentionSource, Trustee,
};

use crate::access::Access;
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::{Caller, Operator, Principal};
use crate::{AppState, audit, content, notifications, placement, policy};

/// A standard deadline of `days` retention, counted from `start`.
pub(crate) fn deadline_from(start: Timestamp, days: u32) -> Timestamp {
    start
        .checked_add(SignedDuration::from_hours(i64::from(days) * 24))
        .unwrap_or(Timestamp::MAX)
}

#[derive(Debug, Deserialize)]
pub struct SetDeadline {
    pub delete_after: Timestamp,
}

/// `PUT /documents/{id}/retention` — set or move the deletion deadline.
///
/// Only possible at or after archive time (PRESERVE-06: the deadline is
/// often unknown initially and added later). An explicit deadline replaces
/// whatever was in force, including a plan-derived one.
pub async fn set_deadline(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Json(body): Json<SetDeadline>,
) -> Result<Json<DocumentRecord>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = documents::load_locked(&mut tx, id).await?;
    let access = Access::at(&mut tx, &actor, record.folder.as_deref()).await?;

    // Existence masking first (a caller who may not view gets 404), then the
    // lifecycle invariant: the retention clock starts at archiving, so this
    // is a 409 even for callers a policy would otherwise permit — the rule is
    // PRESERVE-06's, not the policy's. The permission check comes last.
    access.authorize(&record, DocumentAction::View)?;
    if !matches!(
        record.status,
        DocumentStatus::Archived | DocumentStatus::Deletable
    ) {
        return Err(ApiError::RetentionBeforeArchive {
            status: record.status,
        });
    }
    access.authorize(&record, DocumentAction::SetRetention)?;

    let now = strata_db::now();
    let previous = record.retention.take();
    record.retention = Some(RetentionDeadline {
        delete_after: body.delete_after,
        source: RetentionSource::Explicit,
        set_by: actor.user.clone(),
        set_at: now,
    });
    record.updated_at = now;
    documents::save(&mut tx, &record).await?;
    let details = json!({ "from": previous, "to": record.retention });
    audit::record(&mut tx, &actor, "retention.set", Some(id.0), details).await?;
    tx.commit().await?;

    Ok(Json(record))
}

/// Destroy a locked document for good: its bytes, its record with
/// everything attached to it (versions, extracted text, dossier references),
/// and issue the certificate into the deletion history (PRESERVE-08).
///
/// Bytes first, certificate second: a failing storage medium leaves the
/// record intact and this returns an error — no certificate may claim a
/// deletion whose blobs still exist. Trying again picks up where it failed.
async fn destroy(
    state: &AppState,
    conn: &mut PgConnection,
    record: DocumentRecord,
    deleted_by: &Actor,
    trigger: DeletionTrigger,
    now: Timestamp,
) -> Result<DeletionCertificate, ApiError> {
    let blobs = content::blobs_of(&mut *conn, record.id).await?;
    for blob in &blobs {
        placement::destroy(state, blob).await?;
    }

    let versions: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM document_versions WHERE document = $1")
            .bind(record.id.0)
            .fetch_one(&mut *conn)
            .await?;
    // Everything else about the document hangs off this row by cascade.
    sqlx::query("DELETE FROM documents WHERE id = $1")
        .bind(record.id.0)
        .execute(&mut *conn)
        .await?;
    let blob_ids: Vec<_> = blobs.iter().map(|blob| blob.id.0).collect();
    sqlx::query("DELETE FROM blobs WHERE id = ANY($1)")
        .bind(blob_ids)
        .execute(&mut *conn)
        .await?;

    let certificate = DeletionCertificate {
        id: CertificateId::new(),
        document: record.id,
        title: record.title,
        doc_type: record.doc_type,
        team: record.team,
        owner: record.owner,
        delete_after: record.retention.map(|deadline| deadline.delete_after),
        deleted_at: now,
        deleted_by: deleted_by.user.clone(),
        trigger,
        versions,
    };
    sqlx::query("INSERT INTO deletions (document, certificate) VALUES ($1, $2)")
        .bind(certificate.document.0)
        .bind(Jsonb(&certificate))
        .execute(&mut *conn)
        .await?;
    let details = json!({ "certificate": certificate.id, "trigger": trigger });
    let subject = Some(certificate.document.0);
    audit::record(conn, deleted_by, "document.deleted", subject, details).await?;
    Ok(certificate)
}

/// `DELETE /documents/{id}` — destroy a document, deadline permitting.
///
/// Requires `delete` permission at the document's current status (baseline:
/// only `deletable` documents, by their owner). While the deletion deadline
/// lies in the future the request is refused (PRESERVE-06); the response is
/// the certificate that proves the deletion (PRESERVE-08).
pub async fn delete_document(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
) -> Result<Json<DeletionCertificate>, ApiError> {
    crate::uninterrupted(async move {
        let now = strata_db::now();
        let mut tx = state.pool.begin().await?;
        let record =
            documents::lock_authorized(&mut tx, id, DocumentAction::Delete, &actor).await?;
        if let Some(deadline) = &record.retention
            && deadline.delete_after > now
        {
            return Err(ApiError::DeletionBlocked {
                document: id,
                until: deadline.delete_after,
            });
        }
        let trigger = DeletionTrigger::Manual;
        let certificate = destroy(&state, &mut tx, record, &actor, trigger, now).await?;
        tx.commit().await?;
        Ok(Json(certificate))
    })
    .await
}

/// What one sweep run did (PRESERVE-07).
#[derive(Debug, Serialize)]
pub struct SweepOutcome {
    /// Documents deleted automatically, as their certificates.
    pub deleted: Vec<DeletionCertificate>,
    /// Notifications issued to responsible persons this run.
    pub notified: Vec<RetentionNotification>,
}

/// `POST /retention/sweep` — act on every expired deletion deadline.
///
/// For each archived or deletable document whose deadline has passed, the
/// document class's plan rule decides (PRESERVE-07): `auto_delete` destroys
/// it with a certificate, `notify_responsible` notifies the owner — once,
/// not on every run. Documents without a matching plan rule are treated as
/// notify: the engine never destroys anything nobody configured it to.
/// Reactivated documents (back in `in_use`) are left alone.
///
/// The engine acts with its own authority here — per-user permissions do not
/// apply, only the plan does. Idempotent: a second run right after finds
/// nothing left to do.
pub async fn sweep(
    State(state): State<Arc<AppState>>,
    Operator(actor): Operator,
) -> Result<Json<SweepOutcome>, ApiError> {
    crate::uninterrupted(async move {
        let mut outcome = SweepOutcome {
            deleted: Vec::new(),
            notified: Vec::new(),
        };
        let candidates: Vec<uuid::Uuid> = sqlx::query_scalar(
            "SELECT id FROM documents
             WHERE retention IS NOT NULL AND status IN ('archived', 'deletable')
             ORDER BY created_at, id",
        )
        .fetch_all(&state.pool)
        .await?;

        for id in candidates {
            // One transaction each: a document that cannot be destroyed now
            // must not undo the others. It stays, and the next sweep retries.
            let id = DocumentId(id);
            if let Err(error) = expire(&state, &actor, id, true, &mut outcome).await {
                tracing::error!(%id, %error, "sweep could not act on an expired document");
            }
        }

        if !outcome.deleted.is_empty() || !outcome.notified.is_empty() {
            tracing::info!(
                by = %actor.user,
                deleted = outcome.deleted.len(),
                notified = outcome.notified.len(),
                "retention sweep acted on expired deadlines"
            );
        }
        Ok(Json(outcome))
    })
    .await
}

/// How often the server looks for deadlines that have passed.
const INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Who the audit trail names for that.
const ACTOR: &str = "retention";

/// Look for deadlines that have passed, for as long as the server runs.
pub async fn check_deadlines(state: Arc<AppState>) {
    loop {
        match check_once(&state).await {
            Ok(0) => {}
            Ok(notified) => tracing::info!(notified, "told people about expired deadlines"),
            Err(error) => tracing::error!(%error, "cannot look for expired deadlines"),
        }
        tokio::time::sleep(INTERVAL).await;
    }
}

/// Tell the responsible persons about documents whose deadline has passed,
/// each of them once (PRESERVE-07). Deletes nothing: also where the plan
/// says `auto_delete`, that takes a `POST /retention/sweep`. Returns how many
/// documents were new.
pub async fn check_once(state: &AppState) -> Result<usize, ApiError> {
    let expired: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM documents d
         WHERE (retention ->> 'delete_after')::timestamptz <= now()
           AND status IN ('archived', 'deletable')
           AND NOT EXISTS (SELECT 1 FROM retention_notifications n WHERE n.document = d.id)
         ORDER BY created_at, id",
    )
    .fetch_all(&state.pool)
    .await?;
    let actor = Actor {
        user: ACTOR.into(),
        ..Actor::default()
    };
    let mut outcome = SweepOutcome {
        deleted: Vec::new(),
        notified: Vec::new(),
    };
    for id in expired {
        let id = DocumentId(id);
        if let Err(error) = expire(state, &actor, id, false, &mut outcome).await {
            tracing::error!(%id, %error, "cannot tell about an expired deadline");
        }
    }
    Ok(outcome.notified.len())
}

/// Do what the plan says about one document, if its deadline has passed.
/// Unless it `may_delete`, somebody is told instead.
async fn expire(
    state: &AppState,
    actor: &Actor,
    id: DocumentId,
    may_delete: bool,
    outcome: &mut SweepOutcome,
) -> Result<(), ApiError> {
    let now = strata_db::now();
    let mut tx = state.pool.begin().await?;
    // Checked again under the lock; it may have changed or gone since.
    let record = match documents::load_locked(&mut tx, id).await {
        Err(ApiError::DocumentNotFound(_)) => return Ok(()),
        loaded => loaded?,
    };
    let archived = matches!(
        record.status,
        DocumentStatus::Archived | DocumentStatus::Deletable
    );
    let Some(deadline) = record.retention.as_ref().filter(|d| d.delete_after <= now) else {
        return Ok(());
    };
    if !archived {
        return Ok(());
    }

    let plan: RetentionPlan = policy::current(&mut tx).await?;
    let action = plan
        .applicable_rule(record.doc_type.as_deref(), record.team.as_deref())
        .map(|rule| rule.on_expiry)
        .unwrap_or(ExpiryAction::NotifyResponsible);
    match action {
        ExpiryAction::AutoDelete if may_delete => {
            let trigger = DeletionTrigger::RetentionExpiry;
            let certificate = destroy(state, &mut tx, record, actor, trigger, now).await?;
            tx.commit().await?;
            outcome.deleted.push(certificate);
        }
        ExpiryAction::AutoDelete | ExpiryAction::NotifyResponsible => {
            let notification = RetentionNotification {
                document: id,
                title: record.title.clone(),
                responsible: record.owner.clone(),
                delete_after: deadline.delete_after,
                created_at: now,
            };
            let added = sqlx::query(
                "INSERT INTO retention_notifications (document, notification) VALUES ($1, $2)
                 ON CONFLICT (document) DO NOTHING",
            )
            .bind(id.0)
            .bind(Jsonb(&notification))
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if added > 0 {
                let details = json!({ "responsible": notification.responsible });
                let news = NewNotification {
                    to: vec![Trustee::User(notification.responsible.clone())],
                    kind: NotificationKind::Retention,
                    subject: String::new(),
                    text: String::new(),
                    document: Some(id),
                    task: None,
                    key: format!("retention:{id}"),
                };
                notifications::add(state, &mut tx, &news).await?;
                audit::record(&mut tx, actor, "retention.notified", Some(id.0), details).await?;
                tx.commit().await?;
                state.new_notifications.notify_one();
                outcome.notified.push(notification);
            }
        }
    }
    Ok(())
}

/// `GET /retention/deletions` — the deletion history, oldest first
/// (PRESERVE-08): every certificate for administrators, those of their own
/// documents for everybody else.
pub async fn deletions_list(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<Json<Vec<Jsonb<DeletionCertificate>>>, ApiError> {
    let certificates = sqlx::query_scalar(
        "SELECT certificate FROM deletions
         WHERE $1 OR certificate ->> 'owner' = $2 ORDER BY seq",
    )
    .bind(caller.identity.administrator)
    .bind(&caller.identity.user)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(certificates))
}

/// `GET /retention/notifications` — expiry notifications issued so far,
/// oldest first (PRESERVE-07): all of them for administrators, for everybody
/// else those they are responsible for.
pub async fn notifications_list(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<Json<Vec<Jsonb<RetentionNotification>>>, ApiError> {
    let notifications = sqlx::query_scalar(
        "SELECT notification FROM retention_notifications
         WHERE $1 OR notification ->> 'responsible' = $2 ORDER BY seq",
    )
    .bind(caller.identity.administrator)
    .bind(&caller.identity.user)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(notifications))
}
