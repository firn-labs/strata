//! Strata core API server — library part.
//!
//! The binary in `main.rs` only wires this router to a TCP listener; all
//! routes, state, and behavior live here so tests can drive the exact same
//! app in-process.
//!
//! Implemented so far:
//! - Built-in accounts, groups, sessions, and API tokens, single sign-on as
//!   an option (ACCESS-11): `/setup`, `/auth/*`, `/users`, `/groups`,
//!   `GET /directory`.
//! - Folders with inherited access lists, overridable per document
//!   (ACCESS-09): `/folders`, `PUT /documents/{id}/access`.
//! - Document records with lifecycle status and transition history
//!   (ACCESS-10), `POST /documents`, `GET /documents`, `GET /documents/{id}`,
//!   `POST /documents/{id}/status`.
//! - Status-based permissions, configurable at runtime (ACCESS-10 ×
//!   ACCESS-09): `GET`/`PUT /policy/status`.
//! - Event feed for workflow triggers (WORKFLOW-08), and acting on behalf of
//!   people for the workflow engine: `GET /events?after=<seq>`,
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
//! - Append-only audit trail (STORE-12): `GET /documents/{id}/audit`,
//!   and `GET /audit` for administrators.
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

mod access;
mod accounts;
mod audit;
pub mod backup;
mod connections;
mod content;
mod crypto;
mod doctypes;
mod documents;
mod dossiers;
mod error;
mod events;
pub mod export;
mod extraction;
mod folders;
mod identity;
mod login;
mod mail;
mod notifications;
mod operations;
mod outbound;
mod password;
mod placement;
mod policy;
mod recognition;
mod retention;
mod search;
mod sso;

pub use accounts::reset_password;
pub use crypto::OperatorKey;
pub use error::ApiError;
pub use extraction::{extract_next, extract_texts};
pub use identity::WORKFLOW_USER;
pub use mail::{MailConfig, MailEncryption, MailLanguage, send_mails, send_next_mail};
pub use placement::StorageBackend;
pub use recognition::{Recognizer, Tesseract, recognize_next, recognize_texts};
pub use retention::{check_deadlines, check_once as check_deadlines_once};
pub use sso::SsoConfig;

use std::sync::{Arc, OnceLock};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::{delete, get, patch, post, put},
};
use jiff::SignedDuration;
use sqlx::PgPool;
use sqlx::migrate::Migrator;
use strata_common::{Health, HealthStatus};

pub const SERVICE: &str = "strata-server";

/// The database schema this service keeps its tables in.
pub const SCHEMA: &str = "strata_server";

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Upload limit unless configured otherwise: 1 GiB.
pub const DEFAULT_MAX_UPLOAD_BYTES: u64 = 1024 * 1024 * 1024;

/// Matches the compose stack.
pub const DEFAULT_PUBLIC_URL: &str = "http://localhost:8000";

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
    /// Where users reach Strata, without a trailing slash.
    public_url: String,
    sso: Option<SsoConfig>,
    /// Allows creating the first administrator; new at every start unless
    /// the operator chose one.
    setup_code: String,
    /// Wakes the text extraction.
    new_content: tokio::sync::Notify,
    recognizer: Option<Arc<dyn Recognizer>>,
    /// Wakes the text recognition.
    new_scans: tokio::sync::Notify,
    mailer: Option<mail::Mailer>,
    backups: Option<backup::Backups>,
    /// Wakes the mailer.
    new_notifications: tokio::sync::Notify,
    /// Clients for the public internet, and for internal networks as well.
    outbound: [OnceLock<reqwest::Client>; 2],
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
            public_url: DEFAULT_PUBLIC_URL.into(),
            sso: None,
            setup_code: identity::random_secret()[..32].to_owned(),
            new_content: tokio::sync::Notify::new(),
            recognizer: None,
            new_scans: tokio::sync::Notify::new(),
            mailer: None,
            backups: None,
            new_notifications: tokio::sync::Notify::new(),
            outbound: Default::default(),
        }
    }

    /// Ask for this code at the first setup instead of a random one.
    pub fn setup_code(mut self, code: &str) -> Self {
        self.setup_code = code.to_owned();
        self
    }

    pub fn max_upload_bytes(mut self, limit: u64) -> Self {
        self.max_upload_bytes = limit;
        self
    }

    /// The address users open in their browser.
    pub fn public_url(mut self, url: &str) -> Self {
        self.public_url = url.trim_end_matches('/').to_owned();
        self
    }

    /// Offer single sign-on.
    pub fn sso(mut self, config: SsoConfig) -> Self {
        self.sso = Some(config);
        self
    }

    /// Recognize the text in scans and photos.
    pub fn recognizer(mut self, recognizer: Arc<dyn Recognizer>) -> Self {
        self.recognizer = Some(recognizer);
        self
    }

    /// Send notifications by e-mail as well.
    pub fn mail(mut self, config: MailConfig) -> Result<Self, String> {
        self.mailer = Some(mail::Mailer::new(config)?);
        Ok(self)
    }

    /// Where backups are kept.
    pub fn backups(mut self, backups: backup::Backups) -> Self {
        self.backups = Some(backups);
        self
    }

    fn outbound(&self, private: bool) -> Result<&reqwest::Client, ApiError> {
        let slot = &self.outbound[usize::from(private)];
        if let Some(client) = slot.get() {
            return Ok(client);
        }
        let client = outbound::client(private).map_err(|error| {
            tracing::error!(%error, "cannot make requests");
            ApiError::Internal
        })?;
        Ok(slot.get_or_init(|| client))
    }

    /// The code `POST /setup` asks for, while there is no administrator.
    pub async fn pending_setup_code(&self) -> Result<Option<&str>, ApiError> {
        let mut conn = self.pool.acquire().await?;
        let done = accounts::administrator_exists(&mut conn).await?;
        Ok((!done).then_some(self.setup_code.as_str()))
    }

    /// Accept `token` from the workflow engine, and no earlier one.
    pub async fn set_workflow_token(&self, token: Option<&str>) -> Result<(), ApiError> {
        let mut tx = self.pool.begin().await?;
        identity::replace_service_token(&mut tx, WORKFLOW_USER, token).await?;
        tx.commit().await?;
        Ok(())
    }

    /// A `Set-Cookie` value. Scripts cannot read the cookie, and other sites
    /// cannot send it along with changes.
    fn cookie(&self, name: &str, value: &str, lifetime: SignedDuration) -> String {
        let secure = if self.public_url.starts_with("https://") {
            "; Secure"
        } else {
            ""
        };
        let seconds = lifetime.as_secs();
        format!("{name}={value}; Path=/; Max-Age={seconds}; HttpOnly; SameSite=Lax{secure}")
    }

    /// The configured issuer, for linking an account to `subject` there.
    fn issuer_for(&self, subject: Option<&str>) -> Result<Option<&str>, ApiError> {
        match (subject, &self.sso) {
            (None, _) => Ok(None),
            (Some(_), Some(sso)) => Ok(Some(&sso.issuer)),
            (Some(_), None) => Err(ApiError::Invalid(
                "sso_subject needs single sign-on to be configured".into(),
            )),
        }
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
        .route("/setup", post(login::setup))
        .route("/auth/options", get(login::options))
        .route("/auth/login", post(login::login))
        .route("/auth/logout", post(login::logout))
        .route("/auth/me", get(login::me))
        .route("/auth/password", post(login::change_password))
        .route("/auth/tokens", get(login::tokens).post(login::create_token))
        .route("/auth/tokens/{id}", delete(login::revoke_token))
        .route("/auth/sso", get(sso::start))
        .route("/auth/sso/callback", get(sso::finish))
        .route("/directory", get(accounts::directory))
        .route("/users", get(accounts::users).post(accounts::create_user))
        .route("/users/{name}", patch(accounts::update_user))
        .route(
            "/groups",
            get(accounts::groups).post(accounts::create_group),
        )
        .route("/groups/{name}", delete(accounts::delete_group))
        .route(
            "/groups/{name}/members/{user}",
            put(accounts::add_member).delete(accounts::remove_member),
        )
        .route("/folders", get(folders::list).post(folders::create))
        .route(
            "/folders/{id}",
            get(folders::show)
                .patch(folders::relocate)
                .delete(folders::delete),
        )
        .route("/folders/{id}/export", get(export::folder))
        .route("/folders/{id}/access", put(folders::set_access))
        .route("/folders/{id}/doc-types", put(folders::set_doc_types))
        .route(
            "/document-types",
            get(doctypes::list).post(doctypes::create),
        )
        .route(
            "/document-types/{name}",
            put(doctypes::replace).delete(doctypes::delete),
        )
        .route("/audit", get(audit::list_all))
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
        .route("/documents/{id}/access", put(documents::set_access))
        .route("/documents/{id}/owner", put(documents::set_owner))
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
        .route(
            "/notifications",
            get(notifications::list).post(notifications::send),
        )
        .route("/notifications/read", post(notifications::mark_read))
        .route("/operations", get(operations::show))
        .route("/operations/texts", get(operations::textless))
        .route("/operations/texts/retry", post(operations::retry_texts))
        .route("/operations/mails/retry", post(operations::retry_mails))
        .route("/connections", get(connections::list))
        .route(
            "/connections/{name}",
            put(connections::set).delete(connections::delete),
        )
        .route("/calls", post(connections::call))
        .route("/events", get(events::list))
        .route("/events/status", get(events::list_status))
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
