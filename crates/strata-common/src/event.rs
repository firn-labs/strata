//! What happens to documents, as the server tells the workflow engine
//! (WORKFLOW-08).

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{DocumentId, DocumentStatus};

/// Names the person a service acts for. Only accepted from Strata services.
pub const ON_BEHALF_OF: &str = "x-strata-on-behalf-of";

/// Names the workflow run a request belongs to, next to [`ON_BEHALF_OF`].
pub const RUN: &str = "x-strata-run";

/// `reason` in the answer to a request on behalf of somebody who no longer
/// has an active account.
pub const PERSON_UNAVAILABLE: &str = "person_unavailable";

/// One entry of `GET /events`.
///
/// `seq` only ever grows, in the order in which changes took effect. A reader
/// continues with `?after=<last seen seq>` and neither misses nor repeats
/// anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentEvent {
    pub seq: u64,
    pub document: DocumentId,
    #[serde(flatten)]
    pub kind: DocumentEventKind,
    /// Where the document was when it happened.
    pub folder: Option<String>,
    pub doc_type: Option<String>,
    /// The person who did it, or for whom a workflow did.
    pub by: String,
    /// The workflow run that caused it, if one did.
    pub run: Option<Uuid>,
    pub at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DocumentEventKind {
    /// Put into a folder: created there, or moved there.
    Filed,
    StatusChanged {
        from: DocumentStatus,
        to: DocumentStatus,
    },
}

/// The answer to `GET /events`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentEvents {
    pub events: Vec<DocumentEvent>,
    /// The newest entry there is, or 0. A new reader starts here.
    pub latest: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_is_part_of_the_event() {
        let event = DocumentEvent {
            seq: 7,
            document: DocumentId::new(),
            kind: DocumentEventKind::StatusChanged {
                from: DocumentStatus::Draft,
                to: DocumentStatus::InUse,
            },
            folder: None,
            doc_type: None,
            by: "nora".into(),
            run: None,
            at: Timestamp::UNIX_EPOCH,
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["event"], "status_changed");
        assert_eq!(json["to"], "in_use");
        assert_eq!(
            serde_json::from_value::<DocumentEvent>(json).unwrap(),
            event
        );
    }
}
