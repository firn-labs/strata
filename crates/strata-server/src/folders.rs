//! Folders and their access lists (ACCESS-09).
//!
//! A folder is addressed by ID; documents and subfolders follow when it is
//! renamed or moved. Rights come from the nearest access list, see
//! `access.rs`. Administrators manage every folder, which lets them set up
//! top-level folders and repair access lists, but not read documents.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{AccessLevel, AccessList, Actor};
use uuid::Uuid;

use crate::access::{self, Access};
use crate::documents::normalize_folder;
use crate::error::ApiError;
use crate::identity::Caller;
use crate::{AppState, accounts, audit, doctypes};

/// A folder as one caller sees it.
#[derive(Debug, Serialize)]
pub struct FolderView {
    pub id: Uuid,
    pub path: String,
    /// The caller's level. `None` for a folder that is only listed because
    /// the caller has access to something below it.
    pub level: Option<AccessLevel>,
    /// The types that may be filed here, wherever that is set. Empty: any,
    /// also documents without a type.
    pub doc_types: Vec<String>,
}

/// A folder with its access rules, for those who manage it.
#[derive(Debug, Serialize)]
pub struct FolderDetails {
    pub id: Uuid,
    pub path: String,
    /// The folder's own list; `None` if it goes by the folder above.
    pub access: Option<AccessList>,
    /// The folder's own choice of types; `None` if it goes by the folder
    /// above.
    pub doc_types: Option<Vec<String>>,
}

type Row = (Uuid, String, Option<Jsonb<AccessList>>, Option<Vec<String>>);

fn details((id, path, access, doc_types): Row) -> FolderDetails {
    FolderDetails {
        id,
        path,
        access: access.map(|Jsonb(list)| list),
        doc_types,
    }
}

/// Load a folder the caller manages. With `lock`, folders stay as they are
/// until the surrounding transaction ends.
async fn load_managed(
    conn: &mut PgConnection,
    caller: &Caller,
    actor: &Actor,
    id: Uuid,
    lock: bool,
) -> Result<FolderDetails, ApiError> {
    if lock {
        lock_tree(&mut *conn).await?;
    }
    let missing = || ApiError::FolderNotFound(id.to_string());
    let row: Row = sqlx::query_as("SELECT id, path, access, doc_types FROM folders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(missing)?;
    let level = Access::at(conn, actor, Some(&row.1))
        .await?
        .folder_level(&row.1);
    match level {
        _ if caller.identity.administrator => Ok(details(row)),
        Some(AccessLevel::Manage) => Ok(details(row)),
        Some(_) => Err(ApiError::NotAllowed("you do not manage this folder")),
        None => Err(missing()),
    }
}

/// Changes to the tree take turns. Reading and filing go on meanwhile.
async fn lock_tree(conn: &mut PgConnection) -> Result<(), ApiError> {
    sqlx::query("LOCK TABLE folders IN SHARE ROW EXCLUSIVE MODE")
        .execute(conn)
        .await?;
    Ok(())
}

/// Whether the caller may put a folder at `path`: at the top level that is
/// up to administrators, elsewhere to those who may edit the folder above.
async fn authorize_placing(
    conn: &mut PgConnection,
    caller: &Caller,
    actor: &Actor,
    path: &str,
) -> Result<Option<AccessLevel>, ApiError> {
    let parent = access::parent(path);
    if let Some(parent) = parent {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM folders WHERE path = $1)")
                .bind(parent)
                .fetch_one(&mut *conn)
                .await?;
        if !exists {
            return Err(ApiError::FolderNotFound(parent.to_owned()));
        }
    }
    if caller.identity.administrator {
        return Ok(Some(AccessLevel::Manage));
    }
    let Some(parent) = parent else {
        return Err(ApiError::NotAllowed(
            "top-level folders are up to administrators",
        ));
    };
    let access = Access::at(conn, actor, Some(parent)).await?;
    access.authorize_filing(parent)?;
    Ok(access.folder_level(parent))
}

/// `GET /folders` — every folder the caller has access to, and the folders
/// leading there, by path.
pub async fn list(
    State(state): State<Arc<AppState>>,
    caller: Caller,
) -> Result<Json<Vec<FolderView>>, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let mut conn = state.pool.acquire().await?;
    let access = Access::everywhere(&mut conn, &actor).await?;
    let rows: Vec<(Uuid, String, Option<Vec<String>>)> =
        sqlx::query_as("SELECT id, path, doc_types FROM folders")
            .fetch_all(&mut *conn)
            .await?;
    let types: HashMap<String, Vec<String>> = rows
        .iter()
        .filter_map(|(_, path, types)| Some((path.clone(), types.clone()?)))
        .collect();
    let mut folders: Vec<FolderView> = rows
        .into_iter()
        .map(|(id, path, _)| {
            let doc_types = access::with_ancestors(&path)
                .find_map(|above| types.get(above))
                .cloned()
                .unwrap_or_default();
            let level = if caller.identity.administrator {
                Some(AccessLevel::Manage)
            } else {
                access.folder_level(&path)
            };
            FolderView {
                id,
                path,
                level,
                doc_types,
            }
        })
        .collect();
    let reachable: std::collections::HashSet<String> = folders
        .iter()
        .filter(|folder| folder.level.is_some())
        .flat_map(|folder| access::with_ancestors(&folder.path).map(str::to_owned))
        .collect();
    folders.retain(|folder| reachable.contains(&folder.path));
    // Sorted here, not in SQL: independent of the database's collation.
    folders.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Json(folders))
}

/// `GET /folders/{id}` — a folder with its access list. Requires `manage`.
pub async fn show(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> Result<Json<FolderDetails>, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let mut conn = state.pool.acquire().await?;
    let folder = load_managed(&mut conn, &caller, &actor, id, false).await?;
    Ok(Json(folder))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateFolder {
    pub path: String,
    /// Requires `manage` in the folder above. Without a list, the folder
    /// goes by the one above; a top-level folder is then closed to everyone.
    pub access: Option<AccessList>,
}

/// `POST /folders` — create a folder. The one above it must exist.
pub async fn create(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Json(body): Json<CreateFolder>,
) -> Result<(StatusCode, Json<FolderDetails>), ApiError> {
    let actor = caller.identity.clone().into_actor();
    let path = normalize_folder(&body.path)?;
    let mut tx = state.pool.begin().await?;
    lock_tree(&mut tx).await?;
    let level = authorize_placing(&mut tx, &caller, &actor, &path).await?;
    if let Some(list) = &body.access {
        if level != Some(AccessLevel::Manage) {
            return Err(ApiError::NotAllowed(
                "only those who manage the folder above can set who has access",
            ));
        }
        access::check_list(&mut tx, list).await?;
    }
    let folder = FolderDetails {
        id: Uuid::new_v4(),
        path,
        access: body.access,
        doc_types: None,
    };
    sqlx::query(
        "INSERT INTO folders (id, path, parent, access, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(folder.id)
    .bind(&folder.path)
    .bind(access::parent(&folder.path))
    .bind(folder.access.as_ref().map(Jsonb))
    .bind(&actor.user)
    .bind(strata_db::now().to_sqlx())
    .execute(&mut *tx)
    .await
    .map_err(|error| accounts::taken(error, "this folder already exists"))?;
    let details = json!({ "path": folder.path, "access": folder.access });
    let subject = Some(folder.id);
    audit::record(&mut tx, &actor.user, "folder.created", subject, details).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(folder)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveFolder {
    pub path: String,
}

/// `PATCH /folders/{id}` — rename or move a folder with everything in it.
/// Where nothing in it has its own access list, the new place's applies.
pub async fn relocate(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
    Json(body): Json<MoveFolder>,
) -> Result<Json<FolderDetails>, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let to = normalize_folder(&body.path)?;
    let mut tx = state.pool.begin().await?;
    let folder = load_managed(&mut tx, &caller, &actor, id, true).await?;
    let from = folder.path;
    if access::with_ancestors(&to)
        .skip(1)
        .any(|above| above == from)
    {
        return Err(ApiError::Conflict(
            "a folder cannot be moved into itself".into(),
        ));
    }
    if access::parent(&from) != access::parent(&to) {
        authorize_placing(&mut tx, &caller, &actor, &to).await?;
    }
    // The parents of everything below, and the documents, follow by cascade.
    sqlx::query(
        "UPDATE folders SET path = $2 || substr(path, length($1) + 1),
             parent = CASE WHEN path = $1 THEN $3 ELSE parent END
         WHERE path = $1 OR starts_with(path, $1 || '/')",
    )
    .bind(&from)
    .bind(&to)
    .bind(access::parent(&to))
    .execute(&mut *tx)
    .await
    .map_err(|error| accounts::taken(error, "there is already a folder with this path"))?;
    let details = json!({ "from": from, "to": to });
    audit::record(&mut tx, &actor.user, "folder.moved", Some(id), details).await?;
    tx.commit().await?;
    Ok(Json(FolderDetails {
        id,
        path: to,
        access: folder.access,
        doc_types: folder.doc_types,
    }))
}

/// `DELETE /folders/{id}` — delete an empty folder.
pub async fn delete(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let mut tx = state.pool.begin().await?;
    let folder = load_managed(&mut tx, &caller, &actor, id, true).await?;
    sqlx::query("DELETE FROM folders WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| match error.as_database_error() {
            Some(e) if e.is_foreign_key_violation() => {
                ApiError::Conflict("the folder still contains something".into())
            }
            _ => error.into(),
        })?;
    let details = json!({ "path": folder.path });
    audit::record(&mut tx, &actor.user, "folder.deleted", Some(id), details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /folders/{id}/access` — set who has access; `null` goes back to the
/// rules of the folder above.
pub async fn set_access(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
    Json(list): Json<Option<AccessList>>,
) -> Result<Json<FolderDetails>, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let mut tx = state.pool.begin().await?;
    let mut folder = load_managed(&mut tx, &caller, &actor, id, true).await?;
    if let Some(list) = &list {
        access::check_list(&mut tx, list).await?;
    }
    sqlx::query("UPDATE folders SET access = $2 WHERE id = $1")
        .bind(id)
        .bind(list.as_ref().map(Jsonb))
        .execute(&mut *tx)
        .await?;
    let previous = std::mem::replace(&mut folder.access, list);
    let details = json!({ "path": folder.path, "from": previous, "to": folder.access });
    let action = "folder.access_set";
    audit::record(&mut tx, &actor.user, action, Some(id), details).await?;
    tx.commit().await?;
    Ok(Json(folder))
}

/// `PUT /folders/{id}/doc-types` — set which types may be filed here and
/// below; `[]` allows everything, `null` goes back to the folder above.
/// Applies to what is filed or changed from now on.
pub async fn set_doc_types(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
    Json(types): Json<Option<Vec<String>>>,
) -> Result<Json<FolderDetails>, ApiError> {
    let actor = caller.identity.clone().into_actor();
    let mut tx = state.pool.begin().await?;
    let mut folder = load_managed(&mut tx, &caller, &actor, id, true).await?;
    for name in types.iter().flatten() {
        doctypes::find(&mut tx, name).await?;
    }
    sqlx::query("UPDATE folders SET doc_types = $2 WHERE id = $1")
        .bind(id)
        .bind(&types)
        .execute(&mut *tx)
        .await?;
    let previous = std::mem::replace(&mut folder.doc_types, types);
    let details = json!({ "path": folder.path, "from": previous, "to": folder.doc_types });
    let action = "folder.doc_types_set";
    audit::record(&mut tx, &actor.user, action, Some(id), details).await?;
    tx.commit().await?;
    Ok(Json(folder))
}
