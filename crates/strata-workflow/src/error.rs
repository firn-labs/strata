//! API error type with HTTP mappings, mirroring the core server's shape so
//! clients see one error format across services.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::engine::RunId;
use crate::flow::FlowId;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// Also returned when a flow exists but the caller may not see it.
    #[error("flow {0} was not found")]
    FlowNotFound(FlowId),

    #[error("run {0} was not found")]
    RunNotFound(RunId),

    /// Also returned when a task is somebody else's.
    #[error("task {0} was not found")]
    TaskNotFound(uuid::Uuid),

    #[error("flow definition is invalid: {}", .0.join("; "))]
    InvalidFlow(Vec<String>),

    #[error("node {node:?} cannot start a run: {reason}")]
    NotATrigger { node: String, reason: &'static str },

    #[error("import is invalid: {0}")]
    InvalidImport(String),

    #[error(
        "import conflicts with existing flows ({0}); \
         re-run with ?on_conflict=replace or ?on_conflict=skip"
    )]
    ImportConflict(String),

    #[error("text must not contain NUL characters")]
    InvalidText,

    /// Details go to the log, not to the caller.
    #[error("the database could not complete the request")]
    Database(sqlx::Error),

    #[error("{0}")]
    Unauthenticated(&'static str),

    #[error("{0}")]
    NotAllowed(&'static str),

    #[error("{0}")]
    Conflict(String),

    #[error("{0}")]
    Invalid(String),

    /// Without the core server, nobody can be identified.
    #[error("the core server cannot be reached")]
    ServerUnavailable,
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
            ApiError::FlowNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::RunNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::TaskNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::InvalidFlow(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::NotATrigger { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::InvalidImport(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::ImportConflict(_) => StatusCode::CONFLICT,
            ApiError::InvalidText => StatusCode::BAD_REQUEST,
            ApiError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::Unauthenticated(_) => StatusCode::UNAUTHORIZED,
            ApiError::NotAllowed(_) => StatusCode::FORBIDDEN,
            ApiError::Conflict(_) => StatusCode::CONFLICT,
            ApiError::Invalid(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::ServerUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.to_string() });
        if let ApiError::InvalidFlow(problems) = &self {
            body["problems"] = json!(problems);
        }
        (self.status_code(), Json(body)).into_response()
    }
}
