//! Shared domain types used across all Strata services.
//!
//! Anything that crosses a service boundary (IDs, health payloads,
//! common metadata shapes) lives here so the server and the workflow
//! engine always agree on the wire format.

mod access;
mod classification;
mod doctype;
mod dossier;
mod event;
mod identity;
mod integration;
mod policy;
mod retention;
mod search;
mod status;

pub use access::{AccessLevel, AccessList};
pub use classification::{
    BackendLocation, BlobPlacement, ClassificationChange, Confidentiality, PlacementDecision,
    PlacementPolicy, PlacementRule,
};
pub use doctype::{DocumentType, Field, FieldKind, FieldProblem, is_decimal, parse_date};
pub use dossier::{
    DossierAcl, DossierAction, DossierEntry, DossierEntryId, DossierId, EntryReference,
};
pub use event::{
    DocumentEvent, DocumentEventKind, DocumentEvents, ON_BEHALF_OF, PERSON_UNAVAILABLE, RUN,
};
pub use identity::{Identity, SESSION_COOKIE, bearer_token, cookie, is_cross_origin};
pub use integration::{Call, CallAnswer, CallMethod, NewNotification, NotificationKind};
pub use policy::{Actor, DocumentAction, Standing, StatusPolicy, Trustee, Via};
pub use retention::{
    CertificateId, DeletionCertificate, DeletionTrigger, ExpiryAction, RetentionDeadline,
    RetentionNotification, RetentionPlan, RetentionRule, RetentionSource,
};
pub use search::{Comparison, DocumentRef, FilterExpr, FilterParseError, RefParseError};
pub use status::{DocumentStatus, StatusChange, StatusChangedEvent};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique identifier of a document managed by Strata.
///
/// Documents are identified by ID, never by storage path — the path is an
/// implementation detail of the configured storage provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(pub Uuid);

impl DocumentId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for DocumentId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for DocumentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Unique identifier of one stored blob — the bytes of a document version.
///
/// Blobs are written once and never overwritten, so a document can keep any
/// number of versions (STORE-11). The mapping from versions to blobs is the
/// server's business; storage providers only ever see this ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlobId(pub Uuid);

impl BlobId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for BlobId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for BlobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Payload returned by every service's `/healthz` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub service: &'static str,
    pub version: &'static str,
    pub status: HealthStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
    Degraded,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_ids_are_unique() {
        assert_ne!(DocumentId::new(), DocumentId::new());
    }

    #[test]
    fn document_id_serializes_as_plain_uuid_string() {
        let id = DocumentId::new();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
    }
}
