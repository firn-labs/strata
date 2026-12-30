//! The catalog of document types and the rules they set (CAPTURE-10,
//! STORE-13).
//!
//! Administrators define types; those who manage a folder decide which of
//! them it takes. Together that makes information mandatory: a folder that
//! only takes invoices only takes documents with an invoice's fields.
//!
//! What is mandatory may be missing in one place only: a draft outside any
//! folder. Everything else about the rules is in [`enforce`].

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff_sqlx::ToSqlx;
use serde_json::json;
use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{DocumentStatus, DocumentType, Field, FieldProblem, RetentionPlan};

use crate::documents::DocumentRecord;
use crate::error::ApiError;
use crate::identity::{Administrator, Principal};
use crate::{AppState, access, accounts, audit, policy};

type Row = (String, Jsonb<Vec<Field>>);

fn from_row((name, Jsonb(fields)): Row) -> DocumentType {
    DocumentType { name, fields }
}

pub(crate) async fn find(conn: &mut PgConnection, name: &str) -> Result<DocumentType, ApiError> {
    let row: Option<Row> =
        sqlx::query_as("SELECT name, fields FROM document_types WHERE name = $1")
            .bind(name)
            .fetch_optional(conn)
            .await?;
    row.map(from_row)
        .ok_or_else(|| ApiError::TypeNotFound(name.to_owned()))
}

/// Refuse a document its folder does not take or its type finds incomplete.
/// Brings the type's metadata into canonical form.
pub(crate) async fn enforce(
    conn: &mut PgConnection,
    record: &mut DocumentRecord,
) -> Result<(), ApiError> {
    if let Some(folder) = &record.folder {
        let accepted = accepted_types(&mut *conn, folder).await?;
        let fits = match &record.doc_type {
            Some(name) => accepted.contains(name),
            None => false,
        };
        if !accepted.is_empty() && !fits {
            return Err(ApiError::TypeNotAccepted { accepted });
        }
    }
    let Some(name) = &record.doc_type else {
        return Ok(());
    };
    let mut problems = find(conn, name).await?.check(&mut record.metadata);
    if record.folder.is_none() && record.status == DocumentStatus::Draft {
        problems.retain(|_, problem| *problem != FieldProblem::Missing);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(ApiError::FieldProblems(problems))
    }
}

/// The types `folder` takes; empty if it takes anything.
async fn accepted_types(conn: &mut PgConnection, folder: &str) -> Result<Vec<String>, ApiError> {
    let paths: Vec<&str> = access::with_ancestors(folder).collect();
    let nearest: Option<Vec<String>> = sqlx::query_scalar(
        "SELECT doc_types FROM folders WHERE path = ANY($1) AND doc_types IS NOT NULL
         ORDER BY length(path) DESC LIMIT 1",
    )
    .bind(paths)
    .fetch_optional(conn)
    .await?;
    Ok(nearest.unwrap_or_default())
}

/// `GET /document-types` — every type with its fields, by name.
pub async fn list(
    State(state): State<Arc<AppState>>,
    Principal(_actor): Principal,
) -> Result<Json<Vec<DocumentType>>, ApiError> {
    let rows: Vec<Row> =
        sqlx::query_as("SELECT name, fields FROM document_types ORDER BY lower(name)")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows.into_iter().map(from_row).collect()))
}

fn taken(error: sqlx::Error) -> ApiError {
    accounts::taken(error, "there is already a document type with this name")
}

/// `POST /document-types` — define a type.
pub async fn create(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Json(body): Json<DocumentType>,
) -> Result<(StatusCode, Json<DocumentType>), ApiError> {
    let defined = body.tidy().map_err(ApiError::Invalid)?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO document_types (name, fields, created_at) VALUES ($1, $2, $3)")
        .bind(&defined.name)
        .bind(Jsonb(&defined.fields))
        .bind(strata_db::now().to_sqlx())
        .execute(&mut *tx)
        .await
        .map_err(taken)?;
    let details = json!(defined);
    audit::record(&mut tx, &actor.user, "doc_type.created", None, details).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(defined)))
}

/// `PUT /document-types/{name}` — replace a definition; another name renames
/// the type wherever it is used. Documents that do not meet new rules stay as
/// they are until somebody changes their type, fields, or folder.
pub async fn replace(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
    Json(body): Json<DocumentType>,
) -> Result<Json<DocumentType>, ApiError> {
    let defined = body.tidy().map_err(ApiError::Invalid)?;
    let mut tx = state.pool.begin().await?;
    let previous = find(&mut tx, &name).await.map_err(not_found)?;
    // Documents follow by cascade.
    sqlx::query("UPDATE document_types SET name = $2, fields = $3 WHERE name = $1")
        .bind(&name)
        .bind(&defined.name)
        .bind(Jsonb(&defined.fields))
        .execute(&mut *tx)
        .await
        .map_err(taken)?;
    if defined.name != name {
        sqlx::query(
            "UPDATE folders SET doc_types = array_replace(doc_types, $1, $2)
             WHERE $1 = ANY(doc_types)",
        )
        .bind(&name)
        .bind(&defined.name)
        .execute(&mut *tx)
        .await?;
        let mut plan: RetentionPlan = policy::current(&mut tx).await?;
        let mut mentioned = false;
        for rule in &mut plan.rules {
            if rule.doc_type.as_ref() == Some(&name) {
                rule.doc_type = Some(defined.name.clone());
                mentioned = true;
            }
        }
        if mentioned {
            policy::store(&mut tx, &plan).await?;
        }
    }
    let details = json!({ "from": previous, "to": defined });
    audit::record(&mut tx, &actor.user, "doc_type.replaced", None, details).await?;
    tx.commit().await?;
    Ok(Json(defined))
}

/// `DELETE /document-types/{name}` — remove a type that nothing uses.
pub async fn delete(
    State(state): State<Arc<AppState>>,
    Administrator(actor): Administrator,
    Path(name): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    find(&mut tx, &name).await.map_err(not_found)?;
    let in_use = |by: &str| ApiError::Conflict(format!("{by} still use this document type"));
    let folders: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM folders WHERE $1 = ANY(doc_types))")
            .bind(&name)
            .fetch_one(&mut *tx)
            .await?;
    if folders {
        return Err(in_use("folders"));
    }
    let plan: RetentionPlan = policy::current(&mut tx).await?;
    if plan
        .rules
        .iter()
        .any(|r| r.doc_type.as_ref() == Some(&name))
    {
        return Err(in_use("rules of the retention plan"));
    }
    sqlx::query("DELETE FROM document_types WHERE name = $1")
        .bind(&name)
        .execute(&mut *tx)
        .await
        .map_err(|error| match error.as_database_error() {
            Some(e) if e.is_foreign_key_violation() => in_use("documents"),
            _ => error.into(),
        })?;
    let details = json!({ "name": name });
    audit::record(&mut tx, &actor.user, "doc_type.deleted", None, details).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The type is what the request is about, not part of its content.
fn not_found(error: ApiError) -> ApiError {
    match error {
        ApiError::TypeNotFound(_) => ApiError::NotFound(error.to_string()),
        other => other,
    }
}
