//! Flow export and import (WORKFLOW-07).
//!
//! Portability is a first-class feature: a system that accumulates hundreds
//! of flows becomes un-replaceable unless every definition can leave it and
//! come back intact. Exports wrap [`FlowDefinition`]s — the same JSON graphs
//! the editor saves and the engine executes (WORKFLOW-06) — in a small
//! versioned envelope, documented in `docs/flow-export-format.md`.
//!
//! Imports preserve flow ids, so references to a flow stay valid across an
//! export/import cycle, and they are all-or-nothing: the whole envelope is
//! validated (format, version, structure, id collisions) before any flow is
//! stored.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Jsonb;
use uuid::Uuid;

use crate::AppState;
use crate::error::ApiError;
use crate::flow::{FlowDefinition, FlowId, FlowLevel};
use crate::identity::{Administrator, Principal};
use crate::{flows, triggers};

/// Marker naming the export format; importers reject anything else.
pub const EXPORT_FORMAT: &str = "strata-flows";

/// Current version of the export format. Bumped when an older engine could
/// not read what this one writes; older versions stay importable. Version 2
/// added approvals.
pub const EXPORT_VERSION: u32 = 2;

/// The versioned envelope every export produces and every import accepts.
/// A single-flow export uses the same shape, so any export is importable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowExport {
    pub format: String,
    pub version: u32,
    pub flows: Vec<FlowDefinition>,
}

impl FlowExport {
    fn wrap(flows: Vec<FlowDefinition>) -> Self {
        Self {
            format: EXPORT_FORMAT.to_owned(),
            version: EXPORT_VERSION,
            flows,
        }
    }
}

/// What to do when an imported flow's id already exists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnConflict {
    /// Reject the whole import, leaving the engine untouched.
    #[default]
    Fail,
    /// Save the imported definitions as new versions of the existing flows.
    Replace,
    /// Keep the existing definitions and import only the new flows.
    Skip,
}

#[derive(Debug, Default, Deserialize)]
pub struct ImportOptions {
    #[serde(default)]
    pub on_conflict: OnConflict,
}

/// Per-flow outcome of an import, so callers can verify what happened.
#[derive(Debug, Default, Serialize)]
pub struct ImportReport {
    pub imported: Vec<FlowId>,
    pub replaced: Vec<FlowId>,
    /// Left as they are, as asked for or because nothing is different.
    pub skipped: Vec<FlowId>,
    /// What has to be corrected before a flow can be switched on.
    pub problems: BTreeMap<Uuid, Vec<String>>,
}

/// `GET /flows/export` — every definition the caller may see in one envelope;
/// for administrators, that is all of them.
///
/// Ordered by name, then id, so exporting the same engine twice yields the
/// same document — exports stay diffable and testable.
pub async fn export_all(
    State(state): State<Arc<AppState>>,
    caller: Principal,
) -> Result<Json<FlowExport>, ApiError> {
    let flows = flows::visible(&state.pool, &caller).await?;
    Ok(Json(FlowExport::wrap(
        flows.into_iter().map(|flow| flow.definition).collect(),
    )))
}

/// `GET /flows/{id}/export` — one flow, in the same envelope.
pub async fn export_one(
    State(state): State<Arc<AppState>>,
    caller: Principal,
    Path(id): Path<FlowId>,
) -> Result<Json<FlowExport>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let flow = flows::find(&mut conn, &caller, id, FlowLevel::Run).await?;
    Ok(Json(FlowExport::wrap(vec![flow.definition])))
}

/// `POST /flows/import?on_conflict=fail|replace|skip` — import an envelope.
///
/// For administrators, because it can replace anybody's flows. Validation
/// happens up front and the import applies all-or-nothing; a
/// rejected import never leaves the engine partially updated.
///
/// Imported flows are off, and nobody is responsible for them until somebody
/// switches them on: an import must not make anything act on documents.
pub async fn import(
    State(state): State<Arc<AppState>>,
    Administrator(caller): Administrator,
    Query(options): Query<ImportOptions>,
    Json(envelope): Json<FlowExport>,
) -> Result<Json<ImportReport>, ApiError> {
    if envelope.format != EXPORT_FORMAT {
        return Err(ApiError::InvalidImport(format!(
            "unknown format {:?}; this engine imports {EXPORT_FORMAT:?}",
            envelope.format
        )));
    }
    if !(1..=EXPORT_VERSION).contains(&envelope.version) {
        return Err(ApiError::InvalidImport(format!(
            "unsupported format version {}; this engine reads versions 1 to {EXPORT_VERSION}",
            envelope.version
        )));
    }

    let mut seen = HashSet::new();
    for flow in &envelope.flows {
        if !seen.insert(flow.id) {
            return Err(ApiError::InvalidImport(format!(
                "flow {} appears more than once in the export",
                flow.id
            )));
        }
        flow.check_structure().map_err(|reason| {
            ApiError::InvalidImport(format!("flow {} ({:?}): {reason}", flow.id, flow.name))
        })?;
    }

    // Conflicts are checked under the same lock that applies the import, so
    // a concurrent registration cannot slip in between.
    let mut tx = state.pool.begin().await?;
    sqlx::query("LOCK TABLE flows IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    let ids: Vec<_> = envelope.flows.iter().map(|flow| flow.id.0).collect();
    let existing: HashMap<Uuid, Jsonb<FlowDefinition>> = sqlx::query_as(
        "SELECT f.id, v.definition FROM flows f
         JOIN flow_versions v ON v.flow = f.id AND v.version = f.version
         WHERE f.id = ANY($1) AND f.deleted_at IS NULL",
    )
    .bind(ids)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();

    if options.on_conflict == OnConflict::Fail && !existing.is_empty() {
        let conflicts: Vec<_> = envelope
            .flows
            .iter()
            .filter(|flow| existing.contains_key(&flow.id.0))
            .map(|flow| flow.id.to_string())
            .collect();
        return Err(ApiError::ImportConflict(conflicts.join(", ")));
    }

    let mut report = ImportReport::default();
    for flow in envelope.flows {
        match existing.get(&flow.id.0) {
            Some(current) if options.on_conflict == OnConflict::Skip || current.0 == flow => {
                report.skipped.push(flow.id);
                continue;
            }
            Some(_) => {
                sqlx::query("UPDATE flows SET enabled = FALSE WHERE id = $1")
                    .bind(flow.id.0)
                    .execute(&mut *tx)
                    .await?;
                triggers::plan(&mut tx, &flow, false).await?;
                report.replaced.push(flow.id);
            }
            // A flow that was deleted comes back, with its old runs.
            None => {
                sqlx::query(
                    "INSERT INTO flows (id, version) VALUES ($1, 1)
                     ON CONFLICT (id) DO UPDATE SET deleted_at = NULL, access = '{}'",
                )
                .bind(flow.id.0)
                .execute(&mut *tx)
                .await?;
                report.imported.push(flow.id);
            }
        }
        flows::store_version(&mut tx, &flow, None, &caller.actor.user).await?;
        let problems = flow.problems();
        if !problems.is_empty() {
            report.problems.insert(flow.id.0, problems);
        }
    }
    tx.commit().await?;
    Ok(Json(report))
}
