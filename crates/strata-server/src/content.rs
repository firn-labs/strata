//! Document content and its versions (STORE-11).
//!
//! `PUT /documents/{id}/content` never replaces anything: every upload is a
//! new version, attributed to a user and a time. Old versions stay
//! downloadable and can be restored — which again adds a version, so the
//! chain only ever grows. Versions go when their document is destroyed.
//!
//! Content is streamed in both directions and never held in memory as a
//! whole. Where the bytes go is decided in `placement.rs`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::IntoResponse;
use futures_util::stream::{self, TryStreamExt};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use strata_common::{
    Actor, BackendLocation, BlobId, Confidentiality, DocumentAction, DocumentId, PlacementPolicy,
};
use strata_db::parse_enum;
use strata_storage::{BlobReader, StorageError};
use tokio::io::AsyncReadExt;
use tokio_util::io::{ReaderStream, StreamReader};

use crate::crypto::{OperatorKey, hex};
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::Principal;
use crate::{AppState, audit, placement, policy};

const FALLBACK_TYPE: &str = "application/octet-stream";

/// How much of the content is looked at to tell its type.
const SNIFF_LEN: u64 = 8 * 1024;

/// A row of `blobs`.
#[derive(Debug, Clone)]
pub(crate) struct StoredBlob {
    pub id: BlobId,
    pub backend: String,
    pub location: BackendLocation,
    pub encrypted: bool,
    pub size: i64,
    pub sha256: String,
    pub content_type: String,
}

fn blob_from_row(row: PgRow) -> Result<StoredBlob, sqlx::Error> {
    Ok(StoredBlob {
        id: BlobId(row.try_get("id")?),
        backend: row.try_get("backend")?,
        location: parse_enum(row.try_get("location")?)?,
        encrypted: row.try_get("encrypted")?,
        size: row.try_get("size")?,
        sha256: row.try_get("sha256")?,
        content_type: row.try_get("content_type")?,
    })
}

pub(crate) async fn insert_blob(
    conn: &mut PgConnection,
    blob: &StoredBlob,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO blobs (id, backend, location, encrypted, size, sha256, content_type)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(blob.id.0)
    .bind(&blob.backend)
    .bind(blob.location.to_string())
    .bind(blob.encrypted)
    .bind(blob.size)
    .bind(&blob.sha256)
    .bind(&blob.content_type)
    .execute(conn)
    .await?;
    Ok(())
}

/// Every blob the document's versions refer to, each once.
pub(crate) async fn blobs_of(
    conn: &mut PgConnection,
    document: DocumentId,
) -> Result<Vec<StoredBlob>, ApiError> {
    let blobs = sqlx::query(
        "SELECT * FROM blobs WHERE id IN (SELECT blob FROM document_versions WHERE document = $1)",
    )
    .bind(document.0)
    .try_map(blob_from_row)
    .fetch_all(conn)
    .await?;
    Ok(blobs)
}

/// Every blob there is, each with one of the documents it belongs to.
pub(crate) async fn all_blobs(
    conn: &mut PgConnection,
) -> Result<Vec<(StoredBlob, Option<DocumentId>)>, sqlx::Error> {
    sqlx::query(
        "SELECT b.*, (SELECT document FROM document_versions WHERE blob = b.id LIMIT 1) AS document
         FROM blobs b ORDER BY b.id",
    )
    .try_map(|row: PgRow| {
        let document: Option<uuid::Uuid> = row.try_get("document")?;
        Ok((blob_from_row(row)?, document.map(DocumentId)))
    })
    .fetch_all(conn)
    .await
}

/// What passed through an upload stream so far.
#[derive(Default)]
struct Meter {
    size: u64,
    hasher: Sha256,
}

/// The request body as a reader that measures, hashes, and enforces `limit`.
fn metered(body: Body, limit: u64) -> (BlobReader, Arc<Mutex<Meter>>) {
    let meter = Arc::new(Mutex::new(Meter::default()));
    let shared = meter.clone();
    let chunks = body
        .into_data_stream()
        .map_err(std::io::Error::other)
        .and_then(move |chunk| {
            let mut meter = shared.lock().expect("meter lock poisoned");
            meter.size += chunk.len() as u64;
            meter.hasher.update(&chunk);
            std::future::ready(if meter.size > limit {
                Err(std::io::ErrorKind::FileTooLarge.into())
            } else {
                Ok(chunk)
            })
        });
    (Box::pin(StreamReader::new(chunks)), meter)
}

/// The media type of content starting with `head`. What the bytes say beats
/// what the uploader claims, except where they only show a container format
/// (every office document is a ZIP file).
fn media_type(head: &[u8], declared: Option<&str>) -> String {
    let declared = declared.filter(|t| *t != FALLBACK_TYPE && t.contains('/') && t.len() <= 255);
    let detected = infer::get(head).map(|kind| kind.mime_type());
    match (detected, declared) {
        (Some("application/zip" | "application/x-ole-storage") | None, Some(declared)) => declared,
        (Some(detected), _) => detected,
        (None, None) => FALLBACK_TYPE,
    }
    .to_owned()
}

#[derive(Debug, Deserialize)]
pub struct UploadQuery {
    /// Says what changed; kept with the version.
    pub comment: Option<String>,
}

/// `PUT /documents/{id}/content[?comment=…]` — store the raw request body as
/// the document's next version.
pub async fn upload(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Query(query): Query<UploadQuery>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<DocumentRecord>, ApiError> {
    let limit = state.max_upload_bytes;
    let announced: Option<u64> = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse().ok());
    if announced.is_some_and(|size| size > limit) {
        return Err(ApiError::ContentTooLarge { limit });
    }

    crate::uninterrupted(async move {
        // No connection is held while the client takes its time sending.
        let (tier, policy) = {
            let mut conn = state.pool.acquire().await?;
            let record =
                documents::load_authorized(&mut conn, id, DocumentAction::Edit, &actor).await?;
            let policy: PlacementPolicy = policy::current(&mut conn).await?;
            (record.classification, policy)
        };
        let (backend, decision) = placement::place(&state, &policy, tier)?;

        let too_large = |error| match error {
            ApiError::Storage(StorageError::Io(e))
                if e.kind() == std::io::ErrorKind::FileTooLarge =>
            {
                ApiError::ContentTooLarge { limit }
            }
            other => other,
        };
        let (mut reader, meter) = metered(body, limit);
        let mut head = Vec::new();
        (&mut reader)
            .take(SNIFF_LEN)
            .read_to_end(&mut head)
            .await
            .map_err(|e| too_large(StorageError::Io(e).into()))?;
        let declared = headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok());
        let content_type = media_type(&head, declared);
        let content = Box::pin(std::io::Cursor::new(head).chain(reader));

        let blob_id = placement::write(&state, backend, decision, content)
            .await
            .map_err(too_large)?;
        let (size, sha256) = {
            let mut meter = meter.lock().expect("meter lock poisoned");
            let hash = std::mem::take(&mut meter.hasher).finalize();
            (meter.size, hex(&hash))
        };
        let blob = StoredBlob {
            id: blob_id,
            backend: backend.name.clone(),
            location: backend.location,
            encrypted: decision.encrypt,
            size: size as i64,
            sha256,
            content_type,
        };

        let mut tx = state.pool.begin().await?;
        match register(&mut tx, &actor, id, tier, &blob, query.comment).await {
            Ok(record) => {
                // Should the commit fail, whether it took effect is unknown;
                // an unused blob does less harm than a missing one.
                tx.commit().await?;
                state.new_content.notify_one();
                Ok(Json(record))
            }
            Err(error) => {
                tx.rollback().await.ok();
                placement::discard(&state, &blob.backend, blob.id).await;
                Err(error)
            }
        }
    })
    .await
}

/// Make a freshly written blob the document's next version.
async fn register(
    conn: &mut PgConnection,
    actor: &Actor,
    id: DocumentId,
    placed_for: Confidentiality,
    blob: &StoredBlob,
    comment: Option<String>,
) -> Result<DocumentRecord, ApiError> {
    // The upload may have taken a while: permission and classification have
    // to hold now, not when it began.
    let record = documents::lock_authorized(&mut *conn, id, DocumentAction::Edit, actor).await?;
    if record.classification != placed_for {
        return Err(ApiError::ChangedDuringUpload(id));
    }
    insert_blob(&mut *conn, blob).await?;
    add_version(&mut *conn, actor, &record, blob, comment, None).await?;
    documents::load_locked(conn, id).await
}

/// Append a version to the chain and put it in force.
async fn add_version(
    conn: &mut PgConnection,
    actor: &Actor,
    record: &DocumentRecord,
    blob: &StoredBlob,
    comment: Option<String>,
    restored_from: Option<i32>,
) -> Result<(), ApiError> {
    let version = record.version.unwrap_or(0) + 1;
    let now = strata_db::now().to_sqlx();
    sqlx::query(
        "INSERT INTO document_versions
             (document, version, blob, comment, restored_from, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(record.id.0)
    .bind(version)
    .bind(blob.id.0)
    .bind(&comment)
    .bind(restored_from)
    .bind(&actor.user)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE documents SET current_version = $2, updated_at = $3 WHERE id = $1")
        .bind(record.id.0)
        .bind(version)
        .bind(now)
        .execute(&mut *conn)
        .await?;

    let action = match restored_from {
        Some(_) => "version.restored",
        None => "version.created",
    };
    let details = json!({
        "version": version,
        "restored_from": restored_from,
        "comment": comment,
        "size": blob.size,
        "sha256": blob.sha256,
    });
    audit::record(conn, actor, action, Some(record.id.0), details).await
}

/// Open a blob's plaintext, checked against its recorded hash while reading.
pub(crate) async fn open(
    state: &AppState,
    document: DocumentId,
    blob: &StoredBlob,
) -> Result<BlobReader, ApiError> {
    let backend = placement::backend_named(state, &blob.backend)?;
    let stored = backend.provider.get(blob.id).await?;
    open_from(&state.operator_key, document, blob, stored).await
}

/// [`open`] with the blob's bytes at hand.
pub(crate) async fn open_from(
    operator_key: &OperatorKey,
    document: DocumentId,
    blob: &StoredBlob,
    stored: BlobReader,
) -> Result<BlobReader, ApiError> {
    let plaintext = if blob.encrypted {
        operator_key
            .decrypt(blob.id, stored)
            .await
            .map_err(|_| ApiError::UnreadableBlob(document))?
    } else {
        stored
    };

    // The final chunk is only passed on once the whole content checks out,
    // so damaged content never looks like a completed download.
    let expected = (blob.size as u64, blob.sha256.clone());
    let state = (
        ReaderStream::with_capacity(plaintext, 64 * 1024),
        Meter::default(),
        expected,
    );
    let verified = stream::try_unfold(state, |(mut chunks, mut meter, expected)| async move {
        let chunk = chunks.try_next().await?;
        if let Some(chunk) = &chunk {
            meter.size += chunk.len() as u64;
            meter.hasher.update(chunk);
        }
        let complete = meter.size == expected.0
            && (chunk.is_none() || hex(&meter.hasher.clone().finalize()) == expected.1);
        let in_progress = chunk.is_some() && meter.size < expected.0;
        if !complete && !in_progress {
            let damaged = "stored content does not match its checksum";
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                damaged,
            ));
        }
        Ok(chunk.map(|chunk| (chunk, (chunks, meter, expected))))
    });
    Ok(Box::pin(StreamReader::new(Box::pin(verified))))
}

/// `GET /documents/{id}/content` — the content of the version in force.
pub async fn download(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
) -> Result<impl IntoResponse, ApiError> {
    serve(&state, &actor, id, None).await
}

/// `GET /documents/{id}/versions/{version}/content` — any version's content.
pub async fn download_version(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path((id, version)): Path<(DocumentId, i32)>,
) -> Result<impl IntoResponse, ApiError> {
    serve(&state, &actor, id, Some(version)).await
}

async fn serve(
    state: &AppState,
    actor: &Actor,
    id: DocumentId,
    version: Option<i32>,
) -> Result<impl IntoResponse + use<>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let record = documents::load_authorized(&mut conn, id, DocumentAction::View, actor).await?;
    let version = version.or(record.version).ok_or(ApiError::NoContent(id))?;

    let blob = find_blob(&mut conn, id, version).await?;
    let (blob, content) = match open(state, id, &blob).await {
        // A reclassification may have moved the blob just now.
        Err(ApiError::Storage(StorageError::NotFound(_))) => {
            let blob = find_blob(&mut conn, id, version).await?;
            let content = open(state, id, &blob).await?;
            (blob, content)
        }
        opened => (blob, opened?),
    };
    let details = json!({ "version": version });
    audit::record_read(&mut conn, actor, "content.read", &record, details).await?;

    // Uploaded content is untrusted: browsers must save it, not run it.
    let headers = [
        (header::CONTENT_TYPE, blob.content_type),
        (header::CONTENT_LENGTH, blob.size.to_string()),
        (header::CONTENT_DISPOSITION, "attachment".to_owned()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
    ];
    let body = Body::from_stream(ReaderStream::with_capacity(content, 64 * 1024));
    Ok((headers, body))
}

pub(crate) async fn find_blob(
    conn: &mut PgConnection,
    document: DocumentId,
    version: i32,
) -> Result<StoredBlob, ApiError> {
    sqlx::query(
        "SELECT b.* FROM document_versions v JOIN blobs b ON b.id = v.blob
         WHERE v.document = $1 AND v.version = $2",
    )
    .bind(document.0)
    .bind(version)
    .try_map(blob_from_row)
    .fetch_optional(conn)
    .await?
    .ok_or(ApiError::VersionNotFound { document, version })
}

/// One entry of a document's version history.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct VersionInfo {
    pub version: i32,
    pub size: i64,
    pub sha256: String,
    pub content_type: String,
    pub comment: Option<String>,
    /// Set when this version brought an earlier one back.
    pub restored_from: Option<i32>,
    pub created_by: String,
    #[sqlx(try_from = "jiff_sqlx::Timestamp")]
    pub created_at: Timestamp,
}

/// The versions of several documents, oldest first.
pub(crate) async fn versions_of(
    conn: &mut PgConnection,
    documents: &[uuid::Uuid],
) -> Result<HashMap<DocumentId, Vec<VersionInfo>>, ApiError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        document: uuid::Uuid,
        #[sqlx(flatten)]
        info: VersionInfo,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT v.document, v.version, b.size, b.sha256, b.content_type, v.comment,
                v.restored_from, v.created_by, v.created_at
         FROM document_versions v JOIN blobs b ON b.id = v.blob
         WHERE v.document = ANY($1) ORDER BY v.document, v.version",
    )
    .bind(documents)
    .fetch_all(conn)
    .await?;
    let mut versions: HashMap<_, Vec<_>> = HashMap::new();
    for row in rows {
        let document = DocumentId(row.document);
        versions.entry(document).or_default().push(row.info);
    }
    Ok(versions)
}

/// `GET /documents/{id}/versions` — the version history, oldest first.
pub async fn versions(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
) -> Result<Json<Vec<VersionInfo>>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    documents::load_authorized(&mut conn, id, DocumentAction::View, &actor).await?;
    let versions = sqlx::query_as(
        "SELECT v.version, b.size, b.sha256, b.content_type, v.comment, v.restored_from,
                v.created_by, v.created_at
         FROM document_versions v JOIN blobs b ON b.id = v.blob
         WHERE v.document = $1 ORDER BY v.version",
    )
    .bind(id.0)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(versions))
}

#[derive(Debug, Default, Deserialize)]
pub struct RestoreRequest {
    #[serde(default)]
    pub comment: Option<String>,
}

/// `POST /documents/{id}/versions/{version}/restore` — bring an earlier
/// version back as the newest one. Nothing in between is lost.
pub async fn restore(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path((id, version)): Path<(DocumentId, i32)>,
    body: Option<Json<RestoreRequest>>,
) -> Result<Json<DocumentRecord>, ApiError> {
    let comment = body.and_then(|Json(request)| request.comment);
    let mut tx = state.pool.begin().await?;
    let record = documents::lock_authorized(&mut tx, id, DocumentAction::Edit, &actor).await?;
    let blob = find_blob(&mut tx, id, version).await?;
    if record.version == Some(version) {
        return Ok(Json(record));
    }
    add_version(&mut tx, &actor, &record, &blob, comment, Some(version)).await?;
    let record = documents::load_locked(&mut tx, id).await?;
    tx.commit().await?;
    state.new_content.notify_one();
    Ok(Json(record))
}
