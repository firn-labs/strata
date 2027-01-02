//! What the workflow engine asks the server to do besides changing
//! documents: telling people something, and calling other systems.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{DocumentId, Trustee};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    /// A flow has something to say.
    Message,
    /// Somebody is asked to decide.
    Task,
    /// Their decision is overdue.
    TaskOverdue,
    /// The decision of others is overdue, and they may make it instead.
    TaskEscalated,
    /// A document may be deleted from now on (PRESERVE-07).
    Retention,
}

/// The body of `POST /notifications`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewNotification {
    /// Users and groups.
    pub to: Vec<Trustee>,
    pub kind: NotificationKind,
    /// What it comes from, such as the name of the flow.
    pub subject: String,
    #[serde(default)]
    pub text: String,
    pub document: Option<DocumentId>,
    pub task: Option<Uuid>,
    /// Nobody gets two notifications with the same key.
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl CallMethod {
    pub fn name(self) -> &'static str {
        match self {
            CallMethod::Get => "GET",
            CallMethod::Post => "POST",
            CallMethod::Put => "PUT",
            CallMethod::Patch => "PATCH",
            CallMethod::Delete => "DELETE",
        }
    }
}

/// The body of `POST /calls`: a request to another system.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// The name of a connection an administrator set up.
    pub connection: String,
    pub method: CallMethod,
    /// Continues the address of the connection.
    pub path: String,
    pub body: Option<Value>,
    /// The document this is about, for the audit trail.
    pub document: Option<DocumentId>,
    /// Sent along as `Idempotency-Key`, the same for every attempt.
    pub key: String,
}

/// What the other system said.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallAnswer {
    pub status: u16,
    /// `null` unless the answer was JSON.
    pub body: Value,
}
