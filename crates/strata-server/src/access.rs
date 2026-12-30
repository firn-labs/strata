//! Who may do what with which document (ACCESS-09, ACCESS-10).
//!
//! Two questions, both of which must be answered with yes:
//!
//! 1. Does the *place* admit the caller? The access list set nearest to the
//!    document decides: its own, else that of its folder or the closest
//!    folder above. A document outside any folder belongs to its owner alone
//!    until it gets a list of its own.
//! 2. Does the *status policy* allow the action in the document's current
//!    status? It can narrow what the place grants, never widen it.
//!
//! Administrators get no special treatment here. They can change access
//! lists, which leaves a trace in the audit log.

use std::collections::HashMap;

use sqlx::PgConnection;
use sqlx::types::Json as Jsonb;
use strata_common::{
    AccessLevel, AccessList, Actor, DocumentAction, DocumentStatus, Standing, StatusPolicy, Trustee,
};

use crate::documents::DocumentRecord;
use crate::error::ApiError;
use crate::policy;

/// The facts about a document that decide who may do what with it.
#[derive(Clone, Copy)]
pub(crate) struct Governed<'a> {
    pub owner: &'a str,
    pub folder: Option<&'a str>,
    pub access: Option<&'a AccessList>,
    pub status: DocumentStatus,
}

impl<'a> From<&'a DocumentRecord> for Governed<'a> {
    fn from(record: &'a DocumentRecord) -> Self {
        Self {
            owner: &record.owner,
            folder: record.folder.as_deref(),
            access: record.access.as_ref(),
            status: record.status,
        }
    }
}

/// The rules in force, from one caller's point of view.
pub(crate) struct Access<'a> {
    actor: &'a Actor,
    policy: StatusPolicy,
    /// Folders with an access list of their own.
    lists: HashMap<String, AccessList>,
}

impl<'a> Access<'a> {
    /// For decisions about `folder` and the documents in it.
    pub async fn at(
        conn: &mut PgConnection,
        actor: &'a Actor,
        folder: Option<&str>,
    ) -> Result<Self, ApiError> {
        let paths = folder.map(|folder| with_ancestors(folder).collect());
        Self::load(conn, actor, Some(paths.unwrap_or_default())).await
    }

    /// For decisions about any number of documents.
    pub async fn everywhere(conn: &mut PgConnection, actor: &'a Actor) -> Result<Self, ApiError> {
        Self::load(conn, actor, None).await
    }

    async fn load(
        conn: &mut PgConnection,
        actor: &'a Actor,
        paths: Option<Vec<&str>>,
    ) -> Result<Self, ApiError> {
        let lists: Vec<(String, Jsonb<AccessList>)> = sqlx::query_as(
            "SELECT path, access FROM folders
             WHERE access IS NOT NULL AND ($1::text[] IS NULL OR path = ANY($1))",
        )
        .bind(paths)
        .fetch_all(&mut *conn)
        .await?;
        Ok(Self {
            actor,
            policy: policy::current(conn).await?,
            lists: lists
                .into_iter()
                .map(|(path, Jsonb(list))| (path, list))
                .collect(),
        })
    }

    /// The caller's level in a folder.
    pub fn folder_level(&self, folder: &str) -> Option<AccessLevel> {
        with_ancestors(folder)
            .find_map(|path| self.lists.get(path))
            .and_then(|list| list.level(self.actor))
    }

    /// What the document's place grants the caller.
    pub fn document_level<'d>(&self, document: impl Into<Governed<'d>>) -> Option<AccessLevel> {
        let record = document.into();
        if record.folder.is_none() && record.owner == self.actor.user {
            return Some(AccessLevel::Manage);
        }
        match (record.access, record.folder) {
            (Some(list), _) => list.level(self.actor),
            (None, Some(folder)) => self.folder_level(folder),
            (None, None) => None,
        }
    }

    pub fn allows<'d>(&self, document: impl Into<Governed<'d>>, action: DocumentAction) -> bool {
        let record = document.into();
        let required = match action {
            DocumentAction::View | DocumentAction::ViewAudit => AccessLevel::View,
            _ => AccessLevel::Edit,
        };
        let Some(level) = self.document_level(record).filter(|l| *l >= required) else {
            return false;
        };
        let standing = Standing {
            owner: record.owner == self.actor.user,
            manager: level == AccessLevel::Manage,
        };
        self.policy
            .allows(record.status, action, self.actor, standing)
    }

    /// Like [`Self::allows`], as an error. A document the caller may not
    /// view is "not found", so the API never confirms that it exists.
    pub fn authorize(
        &self,
        record: &DocumentRecord,
        action: DocumentAction,
    ) -> Result<(), ApiError> {
        if !self.allows(record, DocumentAction::View) {
            return Err(ApiError::DocumentNotFound(record.id));
        }
        if !self.allows(record, action) {
            return Err(ApiError::Forbidden {
                action,
                status: record.status,
            });
        }
        Ok(())
    }

    /// Whether the caller may file documents or create subfolders here.
    pub fn authorize_filing(&self, folder: &str) -> Result<(), ApiError> {
        match self.folder_level(folder) {
            None => Err(ApiError::FolderNotFound(folder.to_owned())),
            Some(AccessLevel::View) => Err(ApiError::NotAllowed(
                "you may read in this folder, but not file anything there",
            )),
            Some(_) => Ok(()),
        }
    }
}

/// `/a/b/c`, `/a/b`, `/a`.
pub(crate) fn with_ancestors(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| parent(path))
}

/// The folder above, or `None` for a top-level folder.
pub(crate) fn parent(path: &str) -> Option<&str> {
    match path.rsplit_once('/') {
        None | Some(("", _)) => None,
        Some((parent, _)) => Some(parent),
    }
}

/// Refuse users and groups that do not exist: a typo must not turn into
/// access for whoever gets that name later. The names stay locked, so none
/// of them disappears before the caller has stored its rule.
pub(crate) async fn check_trustees(
    conn: &mut PgConnection,
    trustees: Vec<&Trustee>,
) -> Result<(), ApiError> {
    for trustee in trustees {
        let (query, kind, name) = match trustee {
            Trustee::Owner | Trustee::Manager | Trustee::Anyone => continue,
            Trustee::User(name) => (
                "SELECT 1 FROM users WHERE name = $1 FOR KEY SHARE",
                "user",
                name,
            ),
            Trustee::Group(name) => (
                "SELECT 1 FROM groups WHERE name = $1 FOR KEY SHARE",
                "group",
                name,
            ),
        };
        if sqlx::query(query)
            .bind(name)
            .fetch_optional(&mut *conn)
            .await?
            .is_none()
        {
            return Err(ApiError::Invalid(format!("there is no {kind} '{name}'")));
        }
    }
    Ok(())
}

/// Check a list before it is set on a folder or document.
pub(crate) async fn check_list(conn: &mut PgConnection, list: &AccessList) -> Result<(), ApiError> {
    if list
        .trustees()
        .any(|t| matches!(t, Trustee::Owner | Trustee::Manager))
    {
        return Err(ApiError::Invalid(
            "access lists name users, groups, or anyone".into(),
        ));
    }
    check_trustees(conn, list.trustees().collect()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_up_the_folder_path() {
        assert_eq!(
            with_ancestors("/a/b/c").collect::<Vec<_>>(),
            ["/a/b/c", "/a/b", "/a"]
        );
    }
}
