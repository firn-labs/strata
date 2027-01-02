//! API error type with HTTP mappings.

use std::collections::BTreeMap;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use jiff::Timestamp;
use serde_json::json;
use strata_common::{
    Confidentiality, DocumentAction, DocumentId, DocumentStatus, DossierAction, DossierEntryId,
    DossierId, FieldProblem, PERSON_UNAVAILABLE,
};
use strata_storage::StorageError;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// Also returned when a document exists but the caller may not view it,
    /// so the API does not leak which IDs exist.
    #[error("document {0} was not found")]
    DocumentNotFound(DocumentId),

    #[error("action {action:?} is not permitted on a {status} document")]
    Forbidden {
        action: DocumentAction,
        status: DocumentStatus,
    },

    #[error("a {from} document cannot become {to}")]
    InvalidTransition {
        from: DocumentStatus,
        to: DocumentStatus,
    },

    /// Also returned when a dossier exists but the caller may not view it,
    /// mirroring the document rule.
    #[error("dossier {0} was not found")]
    DossierNotFound(DossierId),

    #[error("action {0:?} is not permitted on this dossier")]
    DossierForbidden(DossierAction),

    #[error("dossier entry {0} was not found")]
    EntryNotFound(DossierEntryId),

    #[error("document {document} is already filed in dossier {dossier}")]
    DocumentAlreadyFiled {
        document: DocumentId,
        dossier: DossierId,
    },

    #[error(
        "a deletion deadline can only be set at or after archive time; document is still {status}"
    )]
    RetentionBeforeArchive { status: DocumentStatus },

    #[error("deletion of document {document} is blocked until {until} (PRESERVE-06)")]
    DeletionBlocked {
        document: DocumentId,
        until: Timestamp,
    },

    #[error("document {0} has no stored content")]
    NoContent(DocumentId),

    #[error("document {document} has no version {version}")]
    VersionNotFound { document: DocumentId, version: i32 },

    #[error("content exceeds the upload limit of {limit} bytes")]
    ContentTooLarge { limit: u64 },

    /// The content was placed for a classification that no longer applies.
    #[error("document {0} was reclassified during the upload; please upload again")]
    ChangedDuringUpload(DocumentId),

    #[error("no attached storage backend may hold {tier} documents (STORE-04)")]
    NoPlacementBackend { tier: Confidentiality },

    /// A document's blob lives on a backend that is no longer attached —
    /// an operator configuration error, surfaced rather than masked.
    #[error("storage backend {0} is not attached but still holds document blobs")]
    BackendDetached(String),

    /// Stored bytes could not be decrypted — wrong operator key or a
    /// tampered/corrupted blob.
    #[error("stored content of document {0} could not be decrypted")]
    UnreadableBlob(DocumentId),

    #[error("storage backend failure: {0}")]
    Storage(#[from] StorageError),

    #[error("document {0} has no extracted text")]
    NoExtractedText(DocumentId),

    #[error("invalid filter: {0}")]
    InvalidFilter(String),

    #[error("'{0}' is not a valid folder path; use '/segment/segment' form")]
    InvalidFolder(String),

    #[error("'{0}' is not a valid document reference; expected 'strata:doc:<uuid>'")]
    InvalidReference(String),

    #[error("text must not contain NUL characters")]
    InvalidText,

    /// Details go to the log, not to the caller.
    #[error("the database could not complete the request")]
    Database(sqlx::Error),

    /// A request handler crashed; the panic itself is in the log.
    #[error("the request failed unexpectedly")]
    Internal,

    /// Also returned when a folder exists but the caller has no access.
    #[error("folder {0} was not found")]
    FolderNotFound(String),

    /// The document's type asks for something else (STORE-13).
    #[error("the document lacks information its type requires, or has some that does not fit")]
    FieldProblems(BTreeMap<String, FieldProblem>),

    /// The folder does not take documents of this type, or without one.
    #[error("this folder only takes documents of certain types")]
    TypeNotAccepted { accepted: Vec<String> },

    #[error("there is no document type '{0}'")]
    TypeNotFound(String),

    #[error("{0}")]
    Unauthenticated(&'static str),

    /// A service asked to act for somebody who no longer can.
    #[error("{0} has no active account")]
    PersonUnavailable(String),

    #[error("wrong user name or password")]
    WrongCredentials,

    #[error("too many failed attempts; try again in a minute")]
    TooManyAttempts,

    #[error("{0}")]
    Sso(&'static str),

    /// A system Strata is connected to does not answer.
    #[error("the connection '{0}' does not work at the moment")]
    Unreachable(String),

    // For rules that no caller needs to tell apart by type.
    #[error("{0}")]
    NotAllowed(&'static str),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Conflict(String),

    #[error("{0}")]
    Invalid(String),
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        if strata_db::is_invalid_text(&error) {
            return ApiError::InvalidText;
        }
        tracing::error!(%error, "database error");
        ApiError::Database(error)
    }
}

impl ApiError {
    fn status_code(&self) -> StatusCode {
        match self {
            ApiError::DocumentNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Forbidden { .. } => StatusCode::FORBIDDEN,
            ApiError::InvalidTransition { .. } => StatusCode::CONFLICT,
            ApiError::DossierNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::DossierForbidden(_) => StatusCode::FORBIDDEN,
            ApiError::EntryNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::DocumentAlreadyFiled { .. } => StatusCode::CONFLICT,
            ApiError::RetentionBeforeArchive { .. } => StatusCode::CONFLICT,
            ApiError::DeletionBlocked { .. } => StatusCode::CONFLICT,
            ApiError::NoContent(_) => StatusCode::NOT_FOUND,
            ApiError::VersionNotFound { .. } => StatusCode::NOT_FOUND,
            ApiError::ContentTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
            ApiError::ChangedDuringUpload(_) => StatusCode::CONFLICT,
            ApiError::InvalidText => StatusCode::BAD_REQUEST,
            ApiError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::NoPlacementBackend { .. } => StatusCode::CONFLICT,
            ApiError::BackendDetached(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::UnreadableBlob(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::NoExtractedText(_) => StatusCode::NOT_FOUND,
            ApiError::InvalidFilter(_) => StatusCode::BAD_REQUEST,
            ApiError::InvalidFolder(_) => StatusCode::BAD_REQUEST,
            ApiError::InvalidReference(_) => StatusCode::BAD_REQUEST,
            ApiError::FolderNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::FieldProblems(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::TypeNotAccepted { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::TypeNotFound(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::Unauthenticated(_) => StatusCode::UNAUTHORIZED,
            ApiError::PersonUnavailable(_) => StatusCode::FORBIDDEN,
            ApiError::WrongCredentials => StatusCode::UNAUTHORIZED,
            ApiError::TooManyAttempts => StatusCode::TOO_MANY_REQUESTS,
            ApiError::Sso(_) => StatusCode::FORBIDDEN,
            ApiError::Unreachable(_) => StatusCode::BAD_GATEWAY,
            ApiError::NotAllowed(_) => StatusCode::FORBIDDEN,
            ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Conflict(_) => StatusCode::CONFLICT,
            ApiError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.to_string() });
        match &self {
            ApiError::FieldProblems(problems) => body["fields"] = json!(problems),
            ApiError::TypeNotAccepted { accepted } => body["doc_types"] = json!(accepted),
            ApiError::PersonUnavailable(_) => body["reason"] = json!(PERSON_UNAVAILABLE),
            _ => {}
        }
        (self.status_code(), Json(body)).into_response()
    }
}
