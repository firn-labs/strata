//! Access lists of folders and documents (ACCESS-09).
//!
//! An [`AccessList`] names who may view, edit, and manage. It applies to the
//! folder it is set on and everything below, until a subfolder or a document
//! sets its own: the nearest list decides alone, so one look at it answers
//! who has access.

use serde::{Deserialize, Serialize};

use crate::{Actor, Trustee};

/// What a trustee may do in a place. Each level includes the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessLevel {
    /// See the folder and read its documents.
    View,
    /// File and change documents, and create subfolders.
    Edit,
    /// Decide who has access, and rename, move, or delete the folder.
    Manage,
}

/// Who may do what in a place. Deny by default: whoever is not listed has no
/// access.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AccessList {
    pub view: Vec<Trustee>,
    pub edit: Vec<Trustee>,
    pub manage: Vec<Trustee>,
}

impl AccessList {
    /// The highest level granted to `actor`, or `None` for no access.
    pub fn level(&self, actor: &Actor) -> Option<AccessLevel> {
        [
            (AccessLevel::Manage, &self.manage),
            (AccessLevel::Edit, &self.edit),
            (AccessLevel::View, &self.view),
        ]
        .into_iter()
        .find(|(_, trustees)| actor.matches_any(trustees, false))
        .map(|(level, _)| level)
    }

    pub fn trustees(&self) -> impl Iterator<Item = &Trustee> {
        self.view.iter().chain(&self.edit).chain(&self.manage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_granted_level_counts() {
        let list = AccessList {
            view: vec![Trustee::Anyone],
            edit: vec![Trustee::Group("sales".into())],
            manage: vec![Trustee::User("lea".into())],
        };
        let level = |user: &str, group: &str| {
            list.level(&Actor {
                user: user.into(),
                groups: vec![group.into()],
                ..Actor::default()
            })
        };
        assert_eq!(level("bob", "legal"), Some(AccessLevel::View));
        assert_eq!(level("bob", "sales"), Some(AccessLevel::Edit));
        assert_eq!(level("lea", "sales"), Some(AccessLevel::Manage));
        assert_eq!(
            AccessList::default().level(&Actor {
                user: "lea".into(),
                ..Actor::default()
            }),
            None
        );
    }
}
