//! Dossier ("E-Akte") records and API (STORE-09, STORE-10, ACCESS-09).
//!
//! Dossiers group documents by business context through *references*: the
//! same document may sit in any number of dossiers without being copied.
//! Each dossier carries free, user-extendable metadata (CAPTURE-10 applied
//! to files), its own ACL, and optional per-entry access lists that narrow
//! which entries a viewer sees inside the dossier.
//!
//! Visibility versus administration: per-entry access lists gate *seeing* an
//! entry. Edit and manage operations deliberately work on all entries — a
//! team lead may remove or re-open an entry that is currently hidden from
//! them, which keeps restricted entries administrable and lockout-free.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::types::Json as Jsonb;
use sqlx::{PgConnection, Row};
use strata_common::{
    Actor, DocumentAction, DossierAcl, DossierAction, DossierEntry, DossierEntryId, DossierId,
    EntryReference, Trustee,
};

use crate::access::check_trustees;
use crate::error::ApiError;
use crate::identity::Principal;
use crate::{AppState, audit, documents};

/// An electronic file, as stored. The API returns it through
/// [`DossierView`], which filters entries by the caller's visibility.
#[derive(Debug, Clone)]
pub struct DossierRecord {
    pub id: DossierId,
    pub name: String,
    /// User who created the dossier; `Trustee::Owner` rules match them.
    pub owner: String,
    /// Free, user-extendable metadata (STORE-09 × CAPTURE-10).
    pub metadata: BTreeMap<String, String>,
    pub acl: DossierAcl,
    pub entries: Vec<DossierEntry>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A dossier as one caller sees it: entries they may not see are omitted,
/// and `hidden_entries` says only *how many* were withheld — never what.
#[derive(Debug, Serialize)]
pub struct DossierView {
    pub id: DossierId,
    pub name: String,
    pub owner: String,
    pub metadata: BTreeMap<String, String>,
    pub acl: DossierAcl,
    pub entries: Vec<DossierEntry>,
    pub hidden_entries: usize,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl DossierRecord {
    fn view_for(&self, actor: &Actor) -> DossierView {
        let is_owner = self.owner == actor.user;
        let (visible, hidden): (Vec<&DossierEntry>, Vec<&DossierEntry>) = self
            .entries
            .iter()
            .partition(|entry| entry.visible_to(actor, is_owner));
        DossierView {
            id: self.id,
            name: self.name.clone(),
            owner: self.owner.clone(),
            metadata: self.metadata.clone(),
            acl: self.acl.clone(),
            entries: visible.into_iter().cloned().collect(),
            hidden_entries: hidden.len(),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// Check `action` against the dossier's ACL, treating a denied `View` as
/// "not found" so the API never confirms the existence of dossiers the
/// caller may not see (same rule as for documents).
fn authorize(record: &DossierRecord, action: DossierAction, actor: &Actor) -> Result<(), ApiError> {
    let is_owner = record.owner == actor.user;
    if !record.acl.allows(DossierAction::View, actor, is_owner) {
        return Err(ApiError::DossierNotFound(record.id));
    }
    if !record.acl.allows(action, actor, is_owner) {
        return Err(ApiError::DossierForbidden(action));
    }
    Ok(())
}

fn dossier_from_row(row: PgRow) -> Result<DossierRecord, sqlx::Error> {
    let time = |column: &str| -> Result<Timestamp, sqlx::Error> {
        Ok(row.try_get::<jiff_sqlx::Timestamp, _>(column)?.to_jiff())
    };
    Ok(DossierRecord {
        id: DossierId(row.try_get("id")?),
        name: row.try_get("name")?,
        owner: row.try_get("owner")?,
        metadata: row.try_get::<Jsonb<_>, _>("metadata")?.0,
        acl: row.try_get::<Jsonb<_>, _>("acl")?.0,
        entries: Vec::new(),
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
    })
}

fn entry_from_row(row: PgRow) -> Result<(DossierId, DossierEntry), sqlx::Error> {
    let entry = DossierEntry {
        id: DossierEntryId(row.try_get("id")?),
        reference: row.try_get::<Jsonb<_>, _>("reference")?.0,
        added_by: row.try_get("added_by")?,
        added_at: row
            .try_get::<jiff_sqlx::Timestamp, _>("added_at")?
            .to_jiff(),
        note: row.try_get("note")?,
        access: row
            .try_get::<Option<Jsonb<_>>, _>("access")?
            .map(|Jsonb(access)| access),
    };
    Ok((DossierId(row.try_get("dossier")?), entry))
}

/// Load a dossier the caller may perform `action` on. With `lock`, nobody
/// else can change it until the surrounding transaction ends.
async fn load(
    conn: &mut PgConnection,
    id: DossierId,
    action: DossierAction,
    actor: &Actor,
    lock: bool,
) -> Result<DossierRecord, ApiError> {
    let query = if lock {
        "SELECT * FROM dossiers WHERE id = $1 FOR UPDATE"
    } else {
        "SELECT * FROM dossiers WHERE id = $1"
    };
    let mut record = sqlx::query(query)
        .bind(id.0)
        .try_map(dossier_from_row)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(ApiError::DossierNotFound(id))?;
    authorize(&record, action, actor)?;
    record.entries = sqlx::query("SELECT * FROM dossier_entries WHERE dossier = $1 ORDER BY seq")
        .bind(id.0)
        .try_map(entry_from_row)
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|(_, entry)| entry)
        .collect();
    Ok(record)
}

/// Write back a locked dossier's own fields; entries are changed separately.
async fn save(conn: &mut PgConnection, record: &DossierRecord) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE dossiers SET name = $2, metadata = $3, acl = $4, updated_at = $5 WHERE id = $1",
    )
    .bind(record.id.0)
    .bind(&record.name)
    .bind(Jsonb(&record.metadata))
    .bind(Jsonb(&record.acl))
    .bind(record.updated_at.to_sqlx())
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct CreateDossier {
    pub name: String,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

/// `POST /dossiers` — open a new electronic file, private to its creator.
pub async fn create(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Json(body): Json<CreateDossier>,
) -> Result<(StatusCode, Json<DossierView>), ApiError> {
    let now = strata_db::now();
    let record = DossierRecord {
        id: DossierId::new(),
        name: body.name,
        owner: actor.user.clone(),
        metadata: body.metadata,
        acl: DossierAcl::private_to_owner(),
        entries: Vec::new(),
        created_at: now,
        updated_at: now,
    };
    let view = record.view_for(&actor);

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "INSERT INTO dossiers (id, name, owner, metadata, acl, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $6)",
    )
    .bind(record.id.0)
    .bind(&record.name)
    .bind(&record.owner)
    .bind(Jsonb(&record.metadata))
    .bind(Jsonb(&record.acl))
    .bind(now.to_sqlx())
    .execute(&mut *tx)
    .await?;
    let details = json!({ "name": record.name });
    let subject = Some(record.id.0);
    audit::record(&mut tx, &record.owner, "dossier.created", subject, details).await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(view)))
}

/// `GET /dossiers` — list the dossiers the caller may view.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
) -> Result<Json<Vec<DossierView>>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let mut records = sqlx::query("SELECT * FROM dossiers ORDER BY created_at, id")
        .try_map(dossier_from_row)
        .fetch_all(&mut *conn)
        .await?;
    records.retain(|record| {
        let is_owner = record.owner == actor.user;
        record.acl.allows(DossierAction::View, &actor, is_owner)
    });

    let ids: Vec<_> = records.iter().map(|record| record.id.0).collect();
    let mut entries: HashMap<DossierId, Vec<DossierEntry>> = HashMap::new();
    for (dossier, entry) in
        sqlx::query("SELECT * FROM dossier_entries WHERE dossier = ANY($1) ORDER BY seq")
            .bind(ids)
            .try_map(entry_from_row)
            .fetch_all(&mut *conn)
            .await?
    {
        entries.entry(dossier).or_default().push(entry);
    }
    for record in &mut records {
        record.entries = entries.remove(&record.id).unwrap_or_default();
    }
    Ok(Json(records.iter().map(|r| r.view_for(&actor)).collect()))
}

/// `GET /dossiers/{id}` — one dossier, entries filtered by visibility.
pub async fn show(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DossierId>,
) -> Result<Json<DossierView>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let record = load(&mut conn, id, DossierAction::View, &actor, false).await?;
    Ok(Json(record.view_for(&actor)))
}

#[derive(Debug, Deserialize)]
pub struct UpdateDossier {
    pub name: Option<String>,
    /// When present, replaces the metadata map wholesale. Fetch, extend,
    /// send back — fields stay fully user-defined (CAPTURE-10).
    pub metadata: Option<BTreeMap<String, String>>,
}

/// `PATCH /dossiers/{id}` — rename or reshape the dossier's own metadata.
pub async fn update(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DossierId>,
    Json(body): Json<UpdateDossier>,
) -> Result<Json<DossierView>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load(&mut tx, id, DossierAction::Edit, &actor, true).await?;

    if let Some(name) = body.name {
        record.name = name;
    }
    if let Some(metadata) = body.metadata {
        record.metadata = metadata;
    }
    record.updated_at = strata_db::now();

    save(&mut tx, &record).await?;
    let details = json!({ "name": record.name, "metadata": record.metadata });
    audit::record(&mut tx, &actor.user, "dossier.updated", Some(id.0), details).await?;
    tx.commit().await?;

    Ok(Json(record.view_for(&actor)))
}

/// `PUT /dossiers/{id}/acl` — replace who may view, edit, and manage.
///
/// This is how teams administer their own areas (ACCESS-09): the owner (or
/// anyone granted `manage`) hands rights to named users and groups.
pub async fn replace_acl(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DossierId>,
    Json(acl): Json<DossierAcl>,
) -> Result<Json<DossierView>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load(&mut tx, id, DossierAction::Manage, &actor, true).await?;

    let named = acl.view.iter().chain(&acl.edit).chain(&acl.manage);
    check_trustees(&mut tx, named.collect()).await?;
    let previous = std::mem::replace(&mut record.acl, acl);
    record.updated_at = strata_db::now();

    save(&mut tx, &record).await?;
    let details = json!({ "from": previous, "to": record.acl });
    audit::record(
        &mut tx,
        &actor.user,
        "dossier.acl_replaced",
        Some(id.0),
        details,
    )
    .await?;
    tx.commit().await?;

    Ok(Json(record.view_for(&actor)))
}

#[derive(Debug, Deserialize)]
pub struct AddEntry {
    pub reference: EntryReference,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub access: Option<Vec<Trustee>>,
}

/// `POST /dossiers/{id}/entries` — file a reference into the dossier.
///
/// Document references require the caller to be allowed to *view* that
/// document right now — nobody files documents they cannot see. The same
/// document may be filed into any number of dossiers, but only once per
/// dossier (it is a reference, not a copy — STORE-09).
pub async fn add_entry(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path(id): Path<DossierId>,
    Json(body): Json<AddEntry>,
) -> Result<(StatusCode, Json<DossierView>), ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load(&mut tx, id, DossierAction::Edit, &actor, true).await?;

    if let EntryReference::Document(doc_id) = body.reference {
        documents::load_authorized(&mut tx, doc_id, DocumentAction::View, &actor).await?;
        let already_filed = record
            .entries
            .iter()
            .any(|entry| entry.reference == EntryReference::Document(doc_id));
        if already_filed {
            return Err(ApiError::DocumentAlreadyFiled {
                document: doc_id,
                dossier: id,
            });
        }
    }

    check_trustees(&mut tx, body.access.iter().flatten().collect()).await?;
    let now = strata_db::now();
    let entry = DossierEntry {
        id: DossierEntryId::new(),
        reference: body.reference,
        added_by: actor.user.clone(),
        added_at: now,
        note: body.note,
        access: body.access,
    };
    let document = match entry.reference {
        EntryReference::Document(document) => Some(document.0),
        EntryReference::External { .. } => None,
    };
    sqlx::query(
        "INSERT INTO dossier_entries
             (id, dossier, document, reference, added_by, added_at, note, access)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(entry.id.0)
    .bind(id.0)
    .bind(document)
    .bind(Jsonb(&entry.reference))
    .bind(&entry.added_by)
    .bind(now.to_sqlx())
    .bind(&entry.note)
    .bind(entry.access.as_ref().map(Jsonb))
    .execute(&mut *tx)
    .await?;
    let details = json!({ "entry": entry.id, "reference": entry.reference });
    record.entries.push(entry);
    record.updated_at = now;
    save(&mut tx, &record).await?;
    audit::record(
        &mut tx,
        &actor.user,
        "dossier.entry_added",
        Some(id.0),
        details,
    )
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(record.view_for(&actor))))
}

/// `DELETE /dossiers/{id}/entries/{entry_id}` — take a reference out of the
/// file. The referenced document itself is untouched, as are its references
/// in other dossiers.
pub async fn remove_entry(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path((id, entry_id)): Path<(DossierId, DossierEntryId)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load(&mut tx, id, DossierAction::Edit, &actor, true).await?;

    let position = record.entries.iter().position(|entry| entry.id == entry_id);
    let entry = record
        .entries
        .remove(position.ok_or(ApiError::EntryNotFound(entry_id))?);
    record.updated_at = strata_db::now();
    sqlx::query("DELETE FROM dossier_entries WHERE id = $1")
        .bind(entry_id.0)
        .execute(&mut *tx)
        .await?;

    save(&mut tx, &record).await?;
    let details = json!({ "entry": entry_id, "reference": entry.reference });
    audit::record(
        &mut tx,
        &actor.user,
        "dossier.entry_removed",
        Some(id.0),
        details,
    )
    .await?;
    tx.commit().await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct SetEntryAccess {
    /// The new per-entry access list; `null` lifts the restriction so the
    /// dossier's `view` rule decides alone.
    pub access: Option<Vec<Trustee>>,
}

/// `PUT /dossiers/{id}/entries/{entry_id}/access` — narrow or lift who sees
/// one entry (granular per-document permissions inside a dossier,
/// ACCESS-09). Requires `manage`, like the dossier ACL itself.
pub async fn set_entry_access(
    State(state): State<Arc<AppState>>,
    Principal(actor): Principal,
    Path((id, entry_id)): Path<(DossierId, DossierEntryId)>,
    Json(body): Json<SetEntryAccess>,
) -> Result<Json<DossierView>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let mut record = load(&mut tx, id, DossierAction::Manage, &actor, true).await?;

    let entry = record
        .entries
        .iter_mut()
        .find(|entry| entry.id == entry_id)
        .ok_or(ApiError::EntryNotFound(entry_id))?;
    check_trustees(&mut tx, body.access.iter().flatten().collect()).await?;
    let previous = std::mem::replace(&mut entry.access, body.access);
    let details = json!({ "entry": entry_id, "from": previous, "to": entry.access });
    sqlx::query("UPDATE dossier_entries SET access = $2 WHERE id = $1")
        .bind(entry_id.0)
        .bind(entry.access.as_ref().map(Jsonb))
        .execute(&mut *tx)
        .await?;
    record.updated_at = strata_db::now();
    save(&mut tx, &record).await?;
    let action = "dossier.entry_access_set";
    audit::record(&mut tx, &actor.user, action, Some(id.0), details).await?;
    tx.commit().await?;

    Ok(Json(record.view_for(&actor)))
}
