//! Strata core API server — library part.
//!
//! The binary in `main.rs` only wires this router to a TCP listener; all
//! routes, state, and behavior live here so tests can drive the exact same
//! app in-process.
//!
//! Implemented so far:
//! - Document records with lifecycle status and transition history
//!   (ACCESS-10), `POST /documents`, `GET /documents`, `GET /documents/{id}`,
//!   `POST /documents/{id}/status`.
//! - Status-based permissions, configurable at runtime (ACCESS-10 ×
//!   ACCESS-09): `GET`/`PUT /policy/status`.
//! - Status-change event feed for workflow triggers (WORKFLOW-08):
//!   `GET /events/status?after=<seq>`.
//! - Dossiers ("E-Akte") that group documents by reference, with own
//!   metadata, external references, per-dossier ACLs, and per-entry access
//!   lists (STORE-09, STORE-10, ACCESS-09): `POST`/`GET /dossiers`,
//!   `GET`/`PATCH /dossiers/{id}`, `PUT /dossiers/{id}/acl`,
//!   `POST /dossiers/{id}/entries`,
//!   `DELETE /dossiers/{id}/entries/{entry_id}`,
//!   `PUT /dossiers/{id}/entries/{entry_id}/access`.
//! - Retention and deletion engine (PRESERVE-06/07/08): deletion deadlines
//!   with a per-type/per-team retention plan, deadline-blocked deletion with
//!   certificates and a deletion history, and an expiry sweep that deletes or
//!   notifies per document class: `PUT /documents/{id}/retention`,
//!   `DELETE /documents/{id}`, `GET`/`PUT /retention/plan`,
//!   `POST /retention/sweep`, `GET /retention/deletions`,
//!   `GET /retention/notifications`.
//! - Content versions (STORE-11): every upload adds one; list, download, and
//!   restore them: `PUT`/`GET /documents/{id}/content`,
//!   `GET /documents/{id}/versions`,
//!   `GET /documents/{id}/versions/{version}/content`,
//!   `POST /documents/{id}/versions/{version}/restore`.
//! - Append-only audit trail (STORE-12): `GET /documents/{id}/audit`.
//! - Classification-driven storage placement and encryption (STORE-04 ×
//!   CAPTURE-10): every document carries a confidentiality tier; content
//!   upload derives backend and at-rest encryption from it, and
//!   reclassification re-places non-compliant blobs:
//!   `PUT /documents/{id}/classification`, `GET`/`PUT /policy/placement`.
//! - Search facade (SEARCH-01…05): documents carry keywords, free metadata,
//!   and a filing-structure folder (`PATCH /documents/{id}`), plus extracted
//!   full text supplied by the capture pipeline (CAPTURE-07,
//!   `PUT`/`GET /documents/{id}/text`). One permission-filtered query core
//!   powers full-text + boolean-filter + folder + time-range search
//!   (`GET /search`), folder-tree navigation (`GET /search/folders`),
//!   timeline histograms (`GET /search/timeline`), and stable
//!   `strata:doc:<uuid>` reference resolution (`GET /refs/{reference}`).

mod audit;
mod content;
mod crypto;
mod documents;
mod dossiers;
mod error;
mod events;
mod identity;
mod placement;
mod policy;
mod retention;
mod search;

pub use crypto::OperatorKey;
pub use error::ApiError;
pub use placement::StorageBackend;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{delete, get, post, put},
};
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use strata_common::{Health, HealthStatus};

pub const SERVICE: &str = "strata-server";

/// The database schema this service keeps its tables in.
pub const SCHEMA: &str = "strata_server";

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Upload limit unless configured otherwise: 1 GiB.
pub const DEFAULT_MAX_UPLOAD_BYTES: u64 = 1024 * 1024 * 1024;

/// Limit for extracted text, which arrives as one JSON value.
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;

/// What every request handler works with. All durable state is in the
/// database and on the storage backends.
pub struct AppState {
    pool: PgPool,
    /// Attached storage media, in placement-preference order. Fixed at
    /// startup — attaching backends at runtime is a later concern.
    backends: Vec<StorageBackend>,
    /// Key for all at-rest encryption (STORE-04); owned by the operating
    /// organization, configured at startup.
    operator_key: OperatorKey,
    max_upload_bytes: u64,
}

impl AppState {
    /// State without any storage backend: metadata operations all work,
    /// content upload reports that no backend can take the blob.
    pub fn new(pool: PgPool) -> Self {
        Self::with_storage(pool, Vec::new(), OperatorKey::generate())
    }

    pub fn with_storage(
        pool: PgPool,
        backends: Vec<StorageBackend>,
        operator_key: OperatorKey,
    ) -> Self {
        Self {
            pool,
            backends,
            operator_key,
            max_upload_bytes: DEFAULT_MAX_UPLOAD_BYTES,
        }
    }

    pub fn max_upload_bytes(mut self, limit: u64) -> Self {
        self.max_upload_bytes = limit;
        self
    }

    /// Whether the operator key is the one this installation started with.
    /// The first call remembers it. A different key could not read existing
    /// encrypted content, so the server must not run with it.
    pub async fn operator_key_matches(&self) -> Result<bool, sqlx::Error> {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES ('operator_key_fingerprint', to_jsonb($1::text))
             ON CONFLICT (key) DO NOTHING",
        )
        .bind(self.operator_key.fingerprint())
        .execute(&self.pool)
        .await?;
        sqlx::query_scalar(
            "SELECT value = to_jsonb($1::text) FROM settings WHERE key = 'operator_key_fingerprint'",
        )
        .bind(self.operator_key.fingerprint())
        .fetch_one(&self.pool)
        .await
    }
}

/// Run `work` to its end even if the client hangs up, for requests that
/// change storage and database together and must not stop between the two.
async fn uninterrupted<T: Send + 'static>(
    work: impl Future<Output = Result<T, ApiError>> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::spawn(work).await.unwrap_or(Err(ApiError::Internal))
}

/// Build the full API router.
pub fn app(state: std::sync::Arc<AppState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/documents", post(documents::create).get(documents::list))
        .route(
            "/documents/{id}",
            get(documents::show)
                .patch(documents::update)
                .delete(retention::delete_document),
        )
        .route(
            "/documents/{id}/text",
            put(documents::set_text)
                .get(documents::get_text)
                .layer(DefaultBodyLimit::max(MAX_TEXT_BYTES)),
        )
        .route("/documents/{id}/status", post(documents::change_status))
        .route(
            "/documents/{id}/content",
            put(content::upload).get(content::download),
        )
        .route("/documents/{id}/versions", get(content::versions))
        .route(
            "/documents/{id}/versions/{version}/content",
            get(content::download_version),
        )
        .route(
            "/documents/{id}/versions/{version}/restore",
            post(content::restore),
        )
        .route("/documents/{id}/audit", get(audit::list))
        .route("/documents/{id}/classification", put(placement::reclassify))
        .route("/documents/{id}/retention", put(retention::set_deadline))
        .route("/dossiers", post(dossiers::create).get(dossiers::list))
        .route(
            "/dossiers/{id}",
            get(dossiers::show).patch(dossiers::update),
        )
        .route("/dossiers/{id}/acl", put(dossiers::replace_acl))
        .route("/dossiers/{id}/entries", post(dossiers::add_entry))
        .route(
            "/dossiers/{id}/entries/{entry_id}",
            delete(dossiers::remove_entry),
        )
        .route(
            "/dossiers/{id}/entries/{entry_id}/access",
            put(dossiers::set_entry_access),
        )
        .route(
            "/policy/status",
            get(policy::status_show).put(policy::status_replace),
        )
        .route(
            "/policy/placement",
            get(policy::placement_show).put(policy::placement_replace),
        )
        .route(
            "/retention/plan",
            get(policy::plan_show).put(policy::plan_replace),
        )
        .route("/retention/sweep", post(retention::sweep))
        .route("/retention/deletions", get(retention::deletions_list))
        .route(
            "/retention/notifications",
            get(retention::notifications_list),
        )
        .route("/events/status", get(events::list))
        .route("/search", get(search::search))
        .route("/search/folders", get(search::folders))
        .route("/search/timeline", get(search::timeline))
        .route("/refs/{reference}", get(search::resolve))
        .with_state(state)
}

/// `GET /healthz` — `503` while the database cannot be reached.
async fn healthz(State(state): State<Arc<AppState>>) -> (StatusCode, Json<Health>) {
    let (code, status) = match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (StatusCode::OK, HealthStatus::Ok),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, HealthStatus::Degraded),
    };
    let health = Health {
        service: SERVICE,
        version: env!("CARGO_PKG_VERSION"),
        status,
    };
    (code, Json(health))
}
