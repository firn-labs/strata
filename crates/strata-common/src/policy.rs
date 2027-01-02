//! Status-based permissions (ACCESS-10 × ACCESS-09).
//!
//! A [`StatusPolicy`] declares, for every lifecycle status, which
//! [`DocumentAction`]s are allowed and for whom. "Whom" is expressed as
//! [`Trustee`]s — the document owner, everyone, or named users and groups
//! (ACCESS-09: access is granted to named users and groups).
//!
//! The policy is plain serializable data, administered through the server's
//! API rather than compiled in, so deployments (and later, workflows) can
//! reshape it. [`StatusPolicy::baseline`] is only the shipped starting point.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::DocumentStatus;

/// An operation on a document that permissions can gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentAction {
    /// Read the document and its metadata.
    View,
    /// Modify content or metadata.
    Edit,
    /// File the document in another folder, which can change who has access.
    Move,
    /// Destroy the document (used by the retention engine, PRESERVE-06).
    Delete,
    /// Move the document to another lifecycle status.
    ChangeStatus,
    /// Set or move the document's deletion deadline (PRESERVE-06).
    SetRetention,
    /// Change the document's confidentiality classification (STORE-04).
    Classify,
    /// Read the document's audit trail (STORE-12).
    ViewAudit,
}

impl DocumentAction {
    pub const ALL: [DocumentAction; 8] = [
        DocumentAction::View,
        DocumentAction::Edit,
        DocumentAction::Move,
        DocumentAction::Delete,
        DocumentAction::ChangeStatus,
        DocumentAction::SetRetention,
        DocumentAction::Classify,
        DocumentAction::ViewAudit,
    ];
}

/// Who a permission rule applies to.
///
/// Serializes to `"owner"`, `"manager"`, `"anyone"`, `{"user": "alice"}`, or
/// `{"group": "accounting"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trustee {
    /// The user recorded as the document's owner.
    Owner,
    /// Whoever holds [`Manage`](crate::AccessLevel::Manage) where the
    /// document is filed. Only meaningful in a [`StatusPolicy`].
    Manager,
    /// Any authenticated user.
    Anyone,
    /// A named user (ACCESS-09).
    User(String),
    /// A named group (ACCESS-09).
    Group(String),
}

/// The identity a permission check runs against.
///
/// Deliberately identity-provider-agnostic: the server fills this from its
/// authentication layer, the policy only matches names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Actor {
    pub user: String,
    pub groups: Vec<String>,
    /// Set when a Strata service acts for this person.
    pub via: Option<Via>,
}

/// The service acting on somebody's behalf. It does not change what is
/// allowed; the audit trail names it next to the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Via {
    pub service: String,
    /// The workflow run this is part of.
    pub run: Option<uuid::Uuid>,
}

/// How an actor relates to the object a rule is checked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub owner: bool,
    pub manager: bool,
}

impl From<bool> for Standing {
    /// For objects that only know an owner.
    fn from(owner: bool) -> Self {
        Self {
            owner,
            manager: false,
        }
    }
}

impl Actor {
    fn matches(&self, trustee: &Trustee, standing: Standing) -> bool {
        match trustee {
            Trustee::Anyone => true,
            Trustee::Owner => standing.owner,
            Trustee::Manager => standing.manager,
            Trustee::User(name) => *name == self.user,
            Trustee::Group(name) => self.groups.iter().any(|g| g == name),
        }
    }

    /// Whether any of `trustees` matches this actor. `standing` says how
    /// the actor relates to the object the trustees belong to.
    pub fn matches_any(&self, trustees: &[Trustee], standing: impl Into<Standing>) -> bool {
        let standing = standing.into();
        trustees.iter().any(|t| self.matches(t, standing))
    }
}

/// Permissions per lifecycle status: status → action → allowed trustees.
///
/// A second filter behind the access list of the document's folder: it can
/// take rights away in a status, never grant what the folder denies.
///
/// An action absent from a status's map is denied for everyone — deny by
/// default, allow by explicit rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StatusPolicy {
    pub rules: BTreeMap<DocumentStatus, BTreeMap<DocumentAction, Vec<Trustee>>>,
}

impl StatusPolicy {
    /// Whether `actor` may perform `action` on a document in `status`.
    pub fn allows(
        &self,
        status: DocumentStatus,
        action: DocumentAction,
        actor: &Actor,
        standing: impl Into<Standing>,
    ) -> bool {
        self.rules
            .get(&status)
            .and_then(|actions| actions.get(&action))
            .is_some_and(|trustees| actor.matches_any(trustees, standing))
    }

    /// The policy shipped as the initial server configuration.
    ///
    /// "Anyone" means anyone the folder admits. "In charge" are the owner and
    /// the managers of the folder; they may read the audit trail (STORE-12).
    ///
    /// - **Draft**: private to the owner, who also classifies it (STORE-04).
    /// - **In use**: anyone may view and edit; those in charge refile it,
    ///   move it on or reclassify it.
    /// - **Archived**: anyone may view (PRESERVE-05: archives stay
    ///   accessible), nobody edits; those in charge may reactivate it,
    ///   release it for deletion and set the deletion deadline (PRESERVE-06).
    /// - **Deletable**: visible to and deletable by those in charge (the
    ///   retention engine acts with its own authority, PRESERVE-06/07).
    pub fn baseline() -> Self {
        use DocumentAction::*;
        use DocumentStatus::*;
        use Trustee::{Anyone, Manager, Owner};

        let in_charge = || vec![Owner, Manager];

        let mut rules: BTreeMap<DocumentStatus, BTreeMap<DocumentAction, Vec<Trustee>>> =
            BTreeMap::new();

        rules.insert(
            Draft,
            BTreeMap::from([
                (View, vec![Owner]),
                (Edit, vec![Owner]),
                (Move, vec![Owner]),
                (ChangeStatus, vec![Owner]),
                (Classify, vec![Owner]),
                (ViewAudit, vec![Owner]),
            ]),
        );
        rules.insert(
            InUse,
            BTreeMap::from([
                (View, vec![Anyone]),
                (Edit, vec![Anyone]),
                (Move, in_charge()),
                (ChangeStatus, in_charge()),
                (Classify, in_charge()),
                (ViewAudit, in_charge()),
            ]),
        );
        rules.insert(
            Archived,
            BTreeMap::from([
                (View, vec![Anyone]),
                (ChangeStatus, in_charge()),
                (SetRetention, in_charge()),
                (ViewAudit, in_charge()),
            ]),
        );
        rules.insert(
            Deletable,
            BTreeMap::from([
                (View, in_charge()),
                (Delete, in_charge()),
                (ChangeStatus, in_charge()),
                (SetRetention, in_charge()),
                (ViewAudit, in_charge()),
            ]),
        );

        Self { rules }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DocumentAction::*;
    use DocumentStatus::*;

    fn alice() -> Actor {
        Actor {
            user: "alice".into(),
            groups: vec!["accounting".into()],
            ..Actor::default()
        }
    }

    #[test]
    fn baseline_keeps_drafts_private_to_the_owner() {
        let policy = StatusPolicy::baseline();
        assert!(policy.allows(Draft, View, &alice(), true));
        assert!(policy.allows(Draft, Edit, &alice(), true));
        assert!(!policy.allows(Draft, View, &alice(), false));
    }

    #[test]
    fn baseline_freezes_archived_documents_but_keeps_them_readable() {
        let policy = StatusPolicy::baseline();
        assert!(policy.allows(Archived, View, &alice(), false));
        assert!(
            !policy.allows(Archived, Edit, &alice(), true),
            "not even the owner edits an archive"
        );
    }

    #[test]
    fn unlisted_actions_are_denied_by_default() {
        let policy = StatusPolicy::baseline();
        assert!(!policy.allows(InUse, Delete, &alice(), true));
        let empty = StatusPolicy {
            rules: BTreeMap::new(),
        };
        assert!(!empty.allows(InUse, View, &alice(), true));
    }

    #[test]
    fn named_user_and_group_trustees_match_by_name() {
        let mut rules = BTreeMap::new();
        rules.insert(
            InUse,
            BTreeMap::from([
                (View, vec![Trustee::Group("accounting".into())]),
                (Edit, vec![Trustee::User("bob".into())]),
            ]),
        );
        let policy = StatusPolicy { rules };

        assert!(
            policy.allows(InUse, View, &alice(), false),
            "matched via group"
        );
        assert!(
            !policy.allows(InUse, Edit, &alice(), false),
            "rule names a different user"
        );
    }

    #[test]
    fn policy_roundtrips_through_json_with_readable_shape() {
        let policy = StatusPolicy::baseline();
        let json = serde_json::to_value(&policy).unwrap();
        assert_eq!(json["draft"]["view"], serde_json::json!(["owner"]));
        assert_eq!(json["in_use"]["view"], serde_json::json!(["anyone"]));

        let back: StatusPolicy = serde_json::from_value(json).unwrap();
        assert_eq!(back, policy);
    }

    #[test]
    fn named_trustees_serialize_as_tagged_objects() {
        let json = serde_json::to_value(vec![
            Trustee::User("bob".into()),
            Trustee::Group("accounting".into()),
        ])
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!([{"user": "bob"}, {"group": "accounting"}])
        );
    }
}
