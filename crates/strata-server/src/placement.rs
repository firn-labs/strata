//! Classification-driven storage placement (STORE-04).
//!
//! For every upload the server derives the target backend from the
//! document's confidentiality tier and the placement policy — callers never
//! pick a medium (STORE-01) — and encrypts the bytes with the operator-owned
//! key before they reach any backend the policy says must not see plaintext.
//!
//! Reclassifying a document (`PUT /documents/{id}/classification`) re-checks
//! the blobs of *all* its versions against the new tier: a blob whose
//! placement the new tier forbids is moved (and re-encrypted) before the
//! request returns, so the invariant "placement always satisfies the
//! classification" never holds only eventually.
//!
//! The policy itself is administered at runtime via `GET`/`PUT
//! /policy/placement`, mirroring the status policy.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use strata_common::{
    Actor, BackendLocation, BlobId, ClassificationChange, Confidentiality, DocumentAction,
    DocumentId, PlacementDecision, PlacementPolicy,
};
use strata_storage::{BlobReader, StorageError, StorageProvider};

use crate::content::{self, StoredBlob};
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::Principal;
use crate::{AppState, audit, policy};

/// One storage medium attached to the server.
///
/// `location` is deployment configuration (see [`BackendLocation`]): the
/// admin attaching a backend declares whose infrastructure holds its bytes,
/// because the provider type alone cannot know. Backends are consulted in
/// configuration order; the first one the placement policy permits wins, so
/// preferred (typically internal) media are listed first.
pub struct StorageBackend {
    pub name: String,
    pub location: BackendLocation,
    pub provider: Arc<dyn StorageProvider>,
}

/// Pick the backend for a blob of `tier`: the first configured backend the
/// placement policy allows, together with the policy's conditions.
pub(crate) fn place<'a>(
    state: &'a AppState,
    policy: &PlacementPolicy,
    tier: Confidentiality,
) -> Result<(&'a StorageBackend, PlacementDecision), ApiError> {
    state
        .backends
        .iter()
        .find_map(|backend| {
            policy
                .decide(tier, backend.location)
                .map(|decision| (backend, decision))
        })
        .ok_or(ApiError::NoPlacementBackend { tier })
}

/// Look up the backend a recorded placement points at. Missing means the
/// deployment detached a backend that still holds blobs — an operator
/// error we surface loudly rather than mask.
pub(crate) fn backend_named<'a>(
    state: &'a AppState,
    name: &str,
) -> Result<&'a StorageBackend, ApiError> {
    state
        .backends
        .iter()
        .find(|backend| backend.name == name)
        .ok_or_else(|| ApiError::BackendDetached(name.to_owned()))
}

/// Write `plaintext` to `backend` as a new blob, encrypting if required.
pub(crate) async fn write(
    state: &AppState,
    backend: &StorageBackend,
    decision: PlacementDecision,
    plaintext: BlobReader,
) -> Result<BlobId, ApiError> {
    let id = BlobId::new();
    let data = if decision.encrypt {
        state.operator_key.encrypt(id, plaintext)
    } else {
        plaintext
    };
    backend.provider.put(id, data).await?;
    Ok(id)
}

/// Best-effort removal of a blob no document points at (any more).
pub(crate) async fn discard(state: &AppState, backend: &str, id: BlobId) {
    let result = match backend_named(state, backend) {
        Ok(backend) => backend.provider.delete(id).await.map_err(ApiError::from),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        tracing::warn!(%id, backend, %error, "failed to remove unused blob");
    }
}

/// Destroy stored bytes as part of destroying a document (used by the
/// retention engine, PRESERVE-06/08). A blob that is already gone is
/// tolerated — absence is the goal — but a detached backend or a failing
/// medium is a real error the caller must see.
pub(crate) async fn destroy(state: &AppState, blob: &StoredBlob) -> Result<(), ApiError> {
    let backend = backend_named(state, &blob.backend)?;
    match backend.provider.delete(blob.id).await {
        Ok(()) => Ok(()),
        Err(StorageError::NotFound(id)) => {
            tracing::warn!(%id, backend = %backend.name, "blob already missing at deletion time");
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

#[derive(Debug, Deserialize)]
pub struct ReclassifyRequest {
    pub to: Confidentiality,
    #[serde(default)]
    pub comment: Option<String>,
}

/// `PUT /documents/{id}/classification` — change the confidentiality tier.
///
/// Requires `classify` permission at the document's current status. Blobs
/// whose placement the new tier no longer permits — wrong backend, or
/// missing encryption — are moved and re-encrypted as part of this request.
/// If no attached backend may hold the new tier, the reclassification is
/// refused entirely.
pub async fn reclassify(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Json(body): Json<ReclassifyRequest>,
) -> Result<Json<DocumentRecord>, ApiError> {
    crate::uninterrupted(async move {
        let mut tx = state.pool.begin().await?;
        let mut written = Vec::new();
        match apply(&state, &mut tx, &actor, id, body, &mut written).await {
            Ok((record, superseded)) => {
                tx.commit().await?;
                for blob in superseded {
                    discard(&state, &blob.backend, blob.id).await;
                }
                Ok(Json(record))
            }
            Err(error) => {
                // Nothing was committed: the old blobs still apply, the
                // copies made so far do not.
                tx.rollback().await.ok();
                for (backend, blob) in written {
                    discard(&state, &backend, blob).await;
                }
                Err(error)
            }
        }
    })
    .await
}

/// Reclassify within `conn`'s transaction. Moved blobs are *copied* here and
/// noted in `written`; the caller removes the returned originals once the
/// change is committed, so a crash in between never loses content.
async fn apply(
    state: &AppState,
    conn: &mut PgConnection,
    actor: &Actor,
    id: DocumentId,
    body: ReclassifyRequest,
    written: &mut Vec<(String, BlobId)>,
) -> Result<(DocumentRecord, Vec<StoredBlob>), ApiError> {
    let mut record =
        documents::lock_authorized(&mut *conn, id, DocumentAction::Classify, actor).await?;
    if record.classification == body.to {
        return Ok((record, Vec::new()));
    }

    let policy: PlacementPolicy = policy::current(&mut *conn).await?;
    let mut superseded = Vec::new();
    for blob in content::blobs_of(&mut *conn, id).await? {
        let still_compliant = policy
            .decide(body.to, blob.location)
            .is_some_and(|decision| decision.encrypt == blob.encrypted);
        if still_compliant {
            continue;
        }
        let (target, decision) = place(state, &policy, body.to)?;
        let plaintext = content::open(state, id, &blob).await?;
        let copy = write(state, target, decision, plaintext).await?;
        written.push((target.name.clone(), copy));

        let moved = StoredBlob {
            id: copy,
            backend: target.name.clone(),
            location: target.location,
            encrypted: decision.encrypt,
            ..blob.clone()
        };
        content::insert_blob(&mut *conn, &moved).await?;
        sqlx::query("UPDATE document_versions SET blob = $2 WHERE blob = $1")
            .bind(blob.id.0)
            .bind(moved.id.0)
            .execute(&mut *conn)
            .await?;
        sqlx::query("DELETE FROM blobs WHERE id = $1")
            .bind(blob.id.0)
            .execute(&mut *conn)
            .await?;
        superseded.push(blob);
    }

    let now = strata_db::now();
    let change = ClassificationChange {
        from: record.classification,
        to: body.to,
        by: actor.user.clone(),
        at: now,
        comment: body.comment,
    };
    let details = json!({ "change": change, "blobs_moved": superseded.len() });
    record.classification_history.push(change);
    record.classification = body.to;
    record.updated_at = now;
    documents::save(&mut *conn, &record).await?;
    let action = "classification.changed";
    audit::record(&mut *conn, &actor.user, action, Some(id.0), details).await?;

    let record = documents::load_locked(conn, id).await?;
    Ok((record, superseded))
}
