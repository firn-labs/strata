//! Document records and the lifecycle-status API (ACCESS-10).
//!
//! Records describe documents; their content is stored and versioned in
//! `content.rs`. What matters here is that every document carries a status,
//! that transitions follow the lifecycle rules from `strata-common`, and
//! that every applied transition is appended to the event feed the workflow
//! engine will consume.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::types::Json as Jsonb;
use sqlx::{PgConnection, Row};
use strata_common::{
    AccessLevel, AccessList, Actor, BlobPlacement, ClassificationChange, Confidentiality,
    DocumentAction, DocumentEventKind, DocumentId, DocumentStatus, RetentionDeadline,
    RetentionPlan, RetentionSource, StatusChange, Trustee,
};
use strata_db::parse_enum;

use crate::access::{self, Access};
use crate::error::ApiError;
use crate::identity::{Administrator, Caller, Principal};
use crate::{AppState, audit, doctypes, events, extraction, policy};

/// A managed document, as stored and as returned by the API.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentRecord {
    pub id: DocumentId,
    pub title: String,
    /// User who registered the document; `Trustee::Owner` rules match them.
    pub owner: String,
    /// Document type ("invoice", "contract", …) — what retention-plan rules
    /// match on (PRESERVE-06). One of the types in `doctypes.rs`.
    pub doc_type: Option<String>,
    /// Team the document belongs to — the second retention-plan dimension.
    pub team: Option<String>,
    /// Indexing keywords/tags (CAPTURE-08) — filterable via `keyword:` in
    /// search strings (SEARCH-02). Set by automated indexing or by hand.
    pub keywords: Vec<String>,
    /// Key-value metadata — filterable via `meta.<key>:` (SEARCH-02). What the
    /// document's type asks for is among it, next to anything else.
    pub metadata: BTreeMap<String, String>,
    /// Position in the filing structure, as a normalized `/a/b/c` path
    /// (SEARCH-03). Decides who has access; identity stays the ID, and
    /// refiling never invalidates references (SEARCH-04).
    pub folder: Option<String>,
    /// Who has access, if this document deviates from its folder (ACCESS-09).
    pub access: Option<AccessList>,
    pub status: DocumentStatus,
    /// Confidentiality tier (STORE-04 × CAPTURE-10) — what storage placement
    /// and at-rest encryption are derived from.
    pub classification: Confidentiality,
    /// Number of the content version in force (STORE-11); `None` until
    /// content is uploaded.
    pub version: Option<i32>,
    /// Where that version's content lives.
    pub content: Option<BlobPlacement>,
    /// Deletion deadline (PRESERVE-06): while set and in the future, the
    /// document cannot be deleted.
    pub retention: Option<RetentionDeadline>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Every applied status transition, oldest first (audit trail).
    pub history: Vec<StatusChange>,
    /// Every applied classification change, oldest first (audit trail).
    pub classification_history: Vec<ClassificationChange>,
}

/// `SELECT` for [`from_row`], with everything after `FROM` clause appended.
macro_rules! select_documents {
    ($($tail:literal)?) => {
        concat!(
            "SELECT d.*, v.created_by AS stored_by, v.created_at AS stored_at,
                    b.backend, b.location, b.encrypted, b.size, b.sha256, b.content_type
             FROM documents d
             LEFT JOIN document_versions v ON v.document = d.id AND v.version = d.current_version
             LEFT JOIN blobs b ON b.id = v.blob ",
            $($tail)?
        )
    };
}
pub(crate) use select_documents;

pub(crate) fn from_row(row: PgRow) -> Result<DocumentRecord, sqlx::Error> {
    let time = |column: &str| -> Result<Timestamp, sqlx::Error> {
        Ok(row.try_get::<jiff_sqlx::Timestamp, _>(column)?.to_jiff())
    };
    let version: Option<i32> = row.try_get("current_version")?;
    let content = match version {
        None => None,
        Some(_) => Some(BlobPlacement {
            backend: row.try_get("backend")?,
            location: parse_enum(row.try_get("location")?)?,
            encrypted: row.try_get("encrypted")?,
            size: row.try_get::<i64, _>("size")?.unsigned_abs(),
            sha256: row.try_get("sha256")?,
            content_type: row.try_get("content_type")?,
            stored_by: row.try_get("stored_by")?,
            stored_at: time("stored_at")?,
        }),
    };
    Ok(DocumentRecord {
        id: DocumentId(row.try_get("id")?),
        title: row.try_get("title")?,
        owner: row.try_get("owner")?,
        doc_type: row.try_get("doc_type")?,
        team: row.try_get("team")?,
        keywords: row.try_get("keywords")?,
        metadata: row.try_get::<Jsonb<_>, _>("metadata")?.0,
        folder: row.try_get("folder")?,
        access: row
            .try_get::<Option<Jsonb<_>>, _>("access")?
            .map(|Jsonb(list)| list),
        status: parse_enum(row.try_get("status")?)?,
        classification: parse_enum(row.try_get("classification")?)?,
        version,
        content,
        retention: row
            .try_get::<Option<Jsonb<_>>, _>("retention")?
            .map(|Jsonb(deadline)| deadline),
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
        history: row.try_get::<Jsonb<_>, _>("history")?.0,
        classification_history: row.try_get::<Jsonb<_>, _>("classification_history")?.0,
    })
}

async fn load(conn: &mut PgConnection, id: DocumentId) -> Result<DocumentRecord, ApiError> {
    sqlx::query(select_documents!("WHERE d.id = $1"))
        .bind(id.0)
        .try_map(from_row)
        .fetch_optional(conn)
        .await?
        .ok_or(ApiError::DocumentNotFound(id))
}

/// Load a document the caller may perform `action` on.
pub(crate) async fn load_authorized(
    conn: &mut PgConnection,
    id: DocumentId,
    action: DocumentAction,
    actor: &Actor,
) -> Result<DocumentRecord, ApiError> {
    let record = load(&mut *conn, id).await?;
    Access::at(conn, actor, record.folder.as_deref())
        .await?
        .authorize(&record, action)?;
    Ok(record)
}

/// The titles of those of the documents that the caller may view.
pub(crate) async fn visible_titles(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: &[uuid::Uuid],
) -> Result<HashMap<DocumentId, String>, ApiError> {
    let records: Vec<DocumentRecord> = sqlx::query(select_documents!("WHERE d.id = ANY($1)"))
        .bind(ids)
        .try_map(from_row)
        .fetch_all(&mut *conn)
        .await?;
    let access = Access::everywhere(conn, actor).await?;
    Ok(records
        .into_iter()
        .filter(|record| access.allows(record, DocumentAction::View))
        .map(|record| (record.id, record.title))
        .collect())
}

/// Load a document and keep others from changing it until the surrounding
/// transaction ends.
pub(crate) async fn load_locked(
    conn: &mut PgConnection,
    id: DocumentId,
) -> Result<DocumentRecord, ApiError> {
    // Lock first, read second: the joined version must be the one in force
    // once the lock is ours, not the one from before waiting for it.
    sqlx::query("SELECT 1 FROM documents WHERE id = $1 FOR UPDATE")
        .bind(id.0)
        .execute(&mut *conn)
        .await?;
    sqlx::query(select_documents!("WHERE d.id = $1"))
        .bind(id.0)
        .try_map(from_row)
        .fetch_optional(conn)
        .await?
        .ok_or(ApiError::DocumentNotFound(id))
}

/// [`load_locked`], for a caller who may perform `action`.
pub(crate) async fn lock_authorized(
    conn: &mut PgConnection,
    id: DocumentId,
    action: DocumentAction,
    actor: &Actor,
) -> Result<DocumentRecord, ApiError> {
    let record = load_locked(&mut *conn, id).await?;
    Access::at(conn, actor, record.folder.as_deref())
        .await?
        .authorize(&record, action)?;
    Ok(record)
}

/// Write back every changeable field of a locked document. `version` and
/// `content` belong to `content.rs` and are not touched.
pub(crate) async fn save(conn: &mut PgConnection, record: &DocumentRecord) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE documents SET title = $2, doc_type = $3, team = $4, keywords = $5, metadata = $6,
             folder = $7, status = $8, classification = $9, retention = $10, updated_at = $11,
             history = $12, classification_history = $13, access = $14, owner = $15
         WHERE id = $1",
    )
    .bind(record.id.0)
    .bind(&record.title)
    .bind(&record.doc_type)
    .bind(&record.team)
    .bind(&record.keywords)
    .bind(Jsonb(&record.metadata))
    .bind(&record.folder)
    .bind(record.status.to_string())
    .bind(record.classification.to_string())
    .bind(record.retention.as_ref().map(Jsonb))
    .bind(record.updated_at.to_sqlx())
    .bind(Jsonb(&record.history))
    .bind(Jsonb(&record.classification_history))
    .bind(record.access.as_ref().map(Jsonb))
    .bind(&record.owner)
    .execute(conn)
    .await
    .map_err(|error| gone(error, record))?;
    Ok(())
}

/// The folder or type was there when we checked, but is gone or renamed.
fn gone(error: sqlx::Error, record: &DocumentRecord) -> ApiError {
    let constraint = error
        .as_database_error()
        .filter(|e| e.is_foreign_key_violation())
        .and_then(|e| e.constraint());
    match (constraint, &record.folder, &record.doc_type) {
        (Some("documents_doc_type_fkey"), _, Some(name)) => ApiError::TypeNotFound(name.clone()),
        (Some(_), Some(folder), _) => ApiError::FolderNotFound(folder.clone()),
        _ => error.into(),
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateDocument {
    pub title: String,
    #[serde(default)]
    pub doc_type: Option<String>,
    #[serde(default)]
    pub team: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    /// Filing-structure position; normalized to a `/a/b/c` path.
    #[serde(default)]
    pub folder: Option<String>,
    /// Confidentiality tier the document starts with (STORE-04). Documents
    /// unclassified at capture time default to `internal`: never published
    /// by accident, but not locked to internal-only storage either.
    #[serde(default)]
    pub classification: Option<Confidentiality>,
}

/// Normalize a filing path to `/segment/segment` form: leading slash, no
/// trailing slash, no empty segments. Rejects paths with no segments at all.
pub(crate) fn normalize_folder(raw: &str) -> Result<String, ApiError> {
    let segments: Vec<&str> = raw
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Err(ApiError::InvalidFolder(raw.to_string()));
    }
    Ok(format!("/{}", segments.join("/")))
}

/// `POST /documents` — register a document; it starts life as a draft.
/// Naming a folder requires `edit` there.
pub async fn create(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Json(body): Json<CreateDocument>,
) -> Result<(StatusCode, Json<DocumentRecord>), ApiError> {
    let folder = body.folder.as_deref().map(normalize_folder).transpose()?;
    let mut tx = state.pool.begin().await?;
    if let Some(folder) = &folder {
        Access::at(&mut tx, &actor, Some(folder))
            .await?
            .authorize_filing(folder)?;
    }

    let now = strata_db::now();
    let mut record = DocumentRecord {
        id: DocumentId::new(),
        title: body.title,
        owner: actor.user.clone(),
        doc_type: body.doc_type.filter(|name| !name.is_empty()),
        team: body.team,
        keywords: body.keywords,
        metadata: body.metadata,
        folder,
        access: None,
        status: DocumentStatus::Draft,
        classification: body.classification.unwrap_or(Confidentiality::Internal),
        version: None,
        content: None,
        retention: None,
        created_at: now,
        updated_at: now,
        history: Vec::new(),
        classification_history: Vec::new(),
    };
    doctypes::enforce(&mut tx, &mut record).await?;

    sqlx::query(
        "INSERT INTO documents (id, title, owner, doc_type, team, keywords, metadata, folder,
             status, classification, created_at, updated_at, history, classification_history)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11, '[]', '[]')",
    )
    .bind(record.id.0)
    .bind(&record.title)
    .bind(&record.owner)
    .bind(&record.doc_type)
    .bind(&record.team)
    .bind(&record.keywords)
    .bind(Jsonb(&record.metadata))
    .bind(&record.folder)
    .bind(record.status.to_string())
    .bind(record.classification.to_string())
    .bind(now.to_sqlx())
    .execute(&mut *tx)
    .await
    .map_err(|error| gone(error, &record))?;
    let details = json!({ "title": record.title, "classification": record.classification });
    let subject = Some(record.id.0);
    audit::record(&mut tx, &actor, "document.created", subject, details).await?;
    if record.folder.is_some() {
        // Last, because it makes other filings wait until we commit.
        events::append(&mut tx, &record, DocumentEventKind::Filed, &actor).await?;
    }
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(record)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateDocument {
    pub title: Option<String>,
    /// Empty text clears the type; the same goes for the team.
    pub doc_type: Option<String>,
    pub team: Option<String>,
    pub keywords: Option<Vec<String>>,
    /// Replaces all metadata.
    pub metadata: Option<BTreeMap<String, String>>,
    /// Sets single keys and leaves the others alone; `null` removes a key.
    /// Unlike replacing everything, this cannot undo what somebody else
    /// changed in the meantime.
    pub set_metadata: Option<BTreeMap<String, Option<String>>>,
    /// New filing position; refiling never changes the document's ID or
    /// reference (SEARCH-04). Requires `move` on the document and `edit` in
    /// the new folder, whose access rules then apply. Clearing a folder is
    /// not supported yet.
    pub folder: Option<String>,
}

/// `PATCH /documents/{id}` — update descriptive and indexing fields.
///
/// This is the human-override half of CAPTURE-08: automated indexing (a
/// workflow step) and users go through the same endpoint, so corrected
/// keywords, metadata, and filing are immediately searchable.
pub async fn update(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Json(body): Json<UpdateDocument>,
) -> Result<Json<DocumentRecord>, ApiError> {
    let folder = body.folder.as_deref().map(normalize_folder).transpose()?;

    let mut tx = state.pool.begin().await?;
    let mut record = lock_authorized(&mut tx, id, DocumentAction::Edit, &actor).await?;
    let before = record.clone();

    if let Some(title) = body.title {
        record.title = title;
    }
    if let Some(doc_type) = body.doc_type {
        record.doc_type = Some(doc_type).filter(|value| !value.is_empty());
    }
    if let Some(team) = body.team {
        record.team = Some(team).filter(|value| !value.is_empty());
    }
    if let Some(keywords) = body.keywords {
        record.keywords = keywords;
    }
    if let Some(metadata) = body.metadata {
        record.metadata = metadata;
    }
    for (key, value) in body.set_metadata.unwrap_or_default() {
        match value {
            Some(value) => record.metadata.insert(key, value),
            None => record.metadata.remove(&key),
        };
    }
    if let Some(folder) = folder
        && record.folder.as_ref() != Some(&folder)
    {
        Access::at(&mut tx, &actor, record.folder.as_deref())
            .await?
            .authorize(&record, DocumentAction::Move)?;
        Access::at(&mut tx, &actor, Some(&folder))
            .await?
            .authorize_filing(&folder)?;
        record.folder = Some(folder);
        // Rights granted for the old place do not travel along.
        record.access = None;
    }
    // Only what is being changed has to meet the rules: they may be newer
    // than the document, and its title can be corrected all the same.
    if (&record.doc_type, &record.metadata, &record.folder)
        != (&before.doc_type, &before.metadata, &before.folder)
    {
        doctypes::enforce(&mut tx, &mut record).await?;
    }
    record.updated_at = strata_db::now();

    save(&mut tx, &record).await?;
    let details = changed_fields(&before, &record);
    audit::record(&mut tx, &actor, "document.updated", Some(id.0), details).await?;
    if record.folder != before.folder {
        events::append(&mut tx, &record, DocumentEventKind::Filed, &actor).await?;
    }
    tx.commit().await?;

    Ok(Json(record))
}

/// The descriptive fields that differ, each with its old and new value.
fn changed_fields(before: &DocumentRecord, after: &DocumentRecord) -> serde_json::Value {
    let fields = |record: &DocumentRecord| {
        [
            ("title", json!(record.title)),
            ("doc_type", json!(record.doc_type)),
            ("team", json!(record.team)),
            ("keywords", json!(record.keywords)),
            ("metadata", json!(record.metadata)),
            ("folder", json!(record.folder)),
            ("access", json!(record.access)),
        ]
    };
    fields(before)
        .into_iter()
        .zip(fields(after))
        .filter(|((_, old), (_, new))| old != new)
        .map(|((name, old), (_, new))| (name.to_owned(), json!({ "from": old, "to": new })))
        .collect()
}

/// `PUT /documents/{id}/access` — give the document an access list of its
/// own, or `null` to go by its folder again.
///
/// For those who manage the document's place (for an unfiled document: its
/// owner), and for administrators.
pub async fn set_access(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<DocumentId>,
    Json(list): Json<Option<AccessList>>,
) -> Result<Json<Option<AccessList>>, ApiError> {
    let administrator = caller.identity.administrator;
    let actor = caller.actor();
    let mut tx = state.pool.begin().await?;
    let mut record = load_locked(&mut tx, id).await?;
    if !administrator {
        let access = Access::at(&mut tx, &actor, record.folder.as_deref()).await?;
        access.authorize(&record, DocumentAction::View)?;
        if access.document_level(&record) != Some(AccessLevel::Manage) {
            return Err(ApiError::NotAllowed(
                "only those who manage this document can set who has access",
            ));
        }
    }
    if let Some(list) = &list {
        access::check_list(&mut tx, list).await?;
    }
    let previous = std::mem::replace(&mut record.access, list);
    record.updated_at = strata_db::now();
    save(&mut tx, &record).await?;
    let details = json!({ "from": previous, "to": record.access });
    let action = "document.access_set";
    audit::record(&mut tx, &actor, action, Some(id.0), details).await?;
    tx.commit().await?;
    Ok(Json(record.access))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetOwner {
    pub owner: String,
}

/// `PUT /documents/{id}/owner` — hand a document to somebody else. For
/// administrators, so that the drafts of people who left are not lost.
/// Answers without the record: administrators need not have access to it.
pub async fn set_owner(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(id): Path<DocumentId>,
    Json(body): Json<SetOwner>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load_locked(&mut tx, id).await?;
    let owner = Trustee::User(body.owner.clone());
    access::check_trustees(&mut tx, vec![&owner]).await?;
    let previous = std::mem::replace(&mut record.owner, body.owner);
    record.updated_at = strata_db::now();
    save(&mut tx, &record).await?;
    let details = json!({ "from": previous, "to": record.owner });
    let action = "document.owner_set";
    audit::record(&mut tx, &actor, action, Some(id.0), details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    /// Only return documents currently in this status.
    pub status: Option<DocumentStatus>,
    /// Only documents filed directly in this folder, not in those below.
    pub folder: Option<String>,
    /// Only documents outside any folder.
    #[serde(default)]
    pub unfiled: bool,
}

/// `GET /documents[?status=…&folder=…&unfiled=true]` — list the documents
/// the caller may view.
///
/// The status filter is what lets the archive stay one central, queryable
/// place (PRESERVE-05) instead of a separate silo.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<DocumentRecord>>, ApiError> {
    let folder = query.folder.as_deref().map(normalize_folder).transpose()?;
    let mut conn = state.pool.acquire().await?;
    let access = Access::everywhere(&mut conn, &actor).await?;
    let mut records = sqlx::query(select_documents!(
        "WHERE ($1::text IS NULL OR d.status = $1)
           AND ($2::text IS NULL OR d.folder = $2)
           AND (NOT $3 OR d.folder IS NULL)
         ORDER BY d.created_at, d.id"
    ))
    .bind(query.status.map(|status| status.to_string()))
    .bind(folder)
    .bind(query.unfiled)
    .try_map(from_row)
    .fetch_all(&mut *conn)
    .await?;
    records.retain(|record| access.allows(record, DocumentAction::View));

    Ok(Json(records))
}

/// A document as one caller sees it.
#[derive(Debug, Serialize)]
pub struct DocumentView {
    #[serde(flatten)]
    pub record: DocumentRecord,
    /// What the caller may do with it in its current status.
    pub permitted: Vec<DocumentAction>,
    /// Whether the caller may set who has access.
    pub manageable: bool,
    /// Whether the content can be searched (CAPTURE-07); `None` without any.
    pub text: Option<String>,
}

/// `GET /documents/{id}` — one record, including its transition history and
/// what the caller may do with it.
pub async fn show(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<DocumentId>,
) -> Result<Json<DocumentView>, ApiError> {
    let administrator = caller.identity.administrator;
    let actor = caller.actor();
    let mut conn = state.pool.acquire().await?;
    let record = load(&mut conn, id).await?;
    let access = Access::at(&mut conn, &actor, record.folder.as_deref()).await?;
    access.authorize(&record, DocumentAction::View)?;
    audit::record_read(&mut conn, &actor, "document.read", &record, json!({})).await?;
    let text = extraction::outcome(&mut conn, &record).await?;
    Ok(Json(DocumentView {
        text,
        permitted: DocumentAction::ALL
            .into_iter()
            .filter(|action| access.allows(&record, *action))
            .collect(),
        manageable: administrator || access.document_level(&record) == Some(AccessLevel::Manage),
        record,
    }))
}

/// Machine-readable text extracted from a document's content (CAPTURE-07).
///
/// The server reads documents itself (`extraction.rs`, `recognition.rs`), but
/// text supplied by somebody else takes precedence. It feeds
/// full-text search (SEARCH-01) and long-term readability (PRESERVE-03).
/// Kept beside the record rather than on it so document responses stay
/// small.
#[derive(Debug, Clone, Serialize)]
pub struct ExtractedText {
    pub text: String,
    /// Who supplied the text.
    pub extracted_by: String,
    pub extracted_at: Timestamp,
    /// At least partly recognized in images, so there may be mistakes.
    pub recognized: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetText {
    pub text: String,
}

/// `PUT /documents/{id}/text` — store or replace the extracted full text.
pub async fn set_text(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Json(body): Json<SetText>,
) -> Result<Json<ExtractedText>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let record = lock_authorized(&mut tx, id, DocumentAction::Edit, &actor).await?;

    let extracted = ExtractedText {
        text: body.text,
        extracted_by: actor.user.clone(),
        extracted_at: strata_db::now(),
        recognized: false,
    };
    store_text(&mut tx, id, &extracted, (&actor).into()).await?;
    extraction::supplied(&mut tx, &record).await?;
    tx.commit().await?;

    Ok(Json(extracted))
}

pub(crate) async fn store_text(
    conn: &mut PgConnection,
    id: DocumentId,
    extracted: &ExtractedText,
    by: audit::Author<'_>,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO document_texts (document, text, extracted_by, extracted_at, recognized)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (document) DO UPDATE SET text = EXCLUDED.text,
             extracted_by = EXCLUDED.extracted_by, extracted_at = EXCLUDED.extracted_at,
             recognized = EXCLUDED.recognized",
    )
    .bind(id.0)
    .bind(&extracted.text)
    .bind(&extracted.extracted_by)
    .bind(extracted.extracted_at.to_sqlx())
    .bind(extracted.recognized)
    .execute(&mut *conn)
    .await?;
    let details = json!({
        "characters": extracted.text.chars().count(),
        "recognized": extracted.recognized,
    });
    audit::record(conn, by, "text.stored", Some(id.0), details).await
}

/// `GET /documents/{id}/text` — the stored extracted text, if any.
pub async fn get_text(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
) -> Result<Json<ExtractedText>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let record = load_authorized(&mut conn, id, DocumentAction::View, &actor).await?;

    let extracted = sqlx::query("SELECT * FROM document_texts WHERE document = $1")
        .bind(id.0)
        .try_map(|row: PgRow| {
            Ok(ExtractedText {
                text: row.try_get("text")?,
                extracted_by: row.try_get("extracted_by")?,
                extracted_at: row
                    .try_get::<jiff_sqlx::Timestamp, _>("extracted_at")?
                    .to_jiff(),
                recognized: row.try_get("recognized")?,
            })
        })
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(ApiError::NoExtractedText(id))?;
    audit::record_read(&mut conn, &actor, "text.read", &record, json!({})).await?;
    Ok(Json(extracted))
}

#[derive(Debug, Deserialize)]
pub struct TransitionRequest {
    pub to: DocumentStatus,
    #[serde(default)]
    pub comment: Option<String>,
}

/// `POST /documents/{id}/status` — move a document through its lifecycle.
///
/// The caller needs `change_status` permission *at the document's current
/// status*, and the transition must be one the lifecycle allows. Every
/// applied transition lands in the document's history and on the event feed
/// (WORKFLOW-08: status changes act as workflow triggers).
pub async fn change_status(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DocumentId>,
    Json(body): Json<TransitionRequest>,
) -> Result<Json<DocumentRecord>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = lock_authorized(&mut tx, id, DocumentAction::ChangeStatus, &actor).await?;

    if !record.status.can_transition_to(body.to) {
        return Err(ApiError::InvalidTransition {
            from: record.status,
            to: body.to,
        });
    }

    let leaves_draft = record.status == DocumentStatus::Draft;
    let now = strata_db::now();
    let change = StatusChange {
        from: record.status,
        to: body.to,
        by: actor.user.clone(),
        at: now,
        comment: body.comment,
    };

    record.status = body.to;
    if leaves_draft {
        doctypes::enforce(&mut tx, &mut record).await?;
    }
    record.updated_at = now;
    record.history.push(change.clone());

    // Archiving starts the retention clock (PRESERVE-06): documents without
    // an explicit deadline get the standard one from the retention plan. An
    // already-set deadline — explicit, or from an earlier archiving before a
    // reactivation round-trip — is never overwritten here.
    if record.status == DocumentStatus::Archived && record.retention.is_none() {
        let plan: RetentionPlan = policy::current(&mut tx).await?;
        if let Some(rule) = plan.applicable_rule(record.doc_type.as_deref(), record.team.as_deref())
        {
            record.retention = Some(RetentionDeadline {
                delete_after: crate::retention::deadline_from(now, rule.retain_for_days),
                source: RetentionSource::Plan,
                set_by: actor.user.clone(),
                set_at: now,
            });
        }
    }

    save(&mut tx, &record).await?;
    let details = json!(change);
    audit::record(&mut tx, &actor, "status.changed", Some(id.0), details).await?;
    // Last, because it makes other status changes wait until we commit.
    let event = DocumentEventKind::StatusChanged {
        from: change.from,
        to: change.to,
    };
    events::append(&mut tx, &record, event, &actor).await?;
    tx.commit().await?;

    Ok(Json(record))
}
