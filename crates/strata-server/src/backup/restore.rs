//! Bringing an installation back from a backup.
//!
//! Everything is checked before anything is changed. Files come first: they
//! have names of their own, so they cannot get in the way of what is there.
//! The database follows in one transaction. An interrupted restore has
//! therefore changed nothing that counts, and can simply be repeated.

use anyhow::{Context, bail, ensure};
use semver::Version;
use serde_json::json;
use sqlx::PgConnection;
use strata_common::BlobId;
use tokio::fs;
use uuid::Uuid;

use super::database::Tools;
use super::{BLOBS, Backup, Backups, DUMP, SCHEMAS};
use crate::{AppState, MIGRATOR, SCHEMA, audit, content, placement};

/// What was brought back.
pub struct Restored {
    pub documents: i64,
    pub files: u64,
}

/// Put `backup` in the place of an empty installation or, with `replace`, of
/// whatever there is. No other program may use the database meanwhile.
pub async fn restore(
    state: &AppState,
    backups: &Backups,
    backup: &Backup,
    replace: bool,
) -> anyhow::Result<Restored> {
    let manifest = &backup.manifest;
    check_version(
        &manifest.strata_version,
        manifest.migrations.get(SCHEMA).copied(),
    )?;
    ensure!(
        manifest.operator_key_fingerprint == state.operator_key.fingerprint(),
        "STRATA_OPERATOR_KEY is not the key this backup belongs to; \
         without that key, its encrypted content cannot be read"
    );
    let damage = backup.verify().await?;
    ensure!(
        damage.is_empty(),
        "the backup is damaged, nothing was changed:\n{}",
        damage.join("\n")
    );

    let _lock = super::lock(&state.pool).await?;
    let mut conn = state.pool.acquire().await?;
    let others: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity
         WHERE datname = current_database() AND backend_type = 'client backend'",
    )
    .fetch_one(&mut *conn)
    .await?;
    // All of the pool's own connections show up there as well.
    ensure!(
        others <= i64::from(state.pool.size()),
        "the database is in use; stop the server and the workflow engine first"
    );
    let before = contents(&mut conn).await?;
    if let (Some(before), false) = (&before, replace) {
        bail!(
            "there already is an installation with {} accounts and {} documents. \
             Nothing was changed. To replace all of it with the backup, add --replace",
            before.accounts,
            before.documents
        );
    }

    let mut files = 0;
    let mut kept = Vec::new();
    for path in backup.sums().await?.into_keys() {
        let Some((backend, id)) = blob_at(&path) else {
            continue;
        };
        let backend = placement::backend_named(state, backend)?;
        let file = fs::File::open(backup.path.join(&path)).await?;
        backend
            .provider
            .put(id, Box::pin(file))
            .await
            .with_context(|| format!("cannot store {path}"))?;
        kept.push(id);
        files += 1;
    }

    // Who was signed in back then need not be allowed in today.
    let afterwards = format!("DELETE FROM {SCHEMA}.tokens WHERE kind = 'session';");
    Tools::new(&backups.database_url)?
        .load(&backup.path.join(DUMP), &afterwards)
        .await
        .context("nothing was changed")?;

    // What only the replaced installation had is of no use any more.
    for blob in before.map(|before| before.blobs).unwrap_or_default() {
        if !kept.contains(&blob.id) {
            placement::discard(state, &blob.backend, blob.id).await;
        }
    }
    MIGRATOR
        .run(&state.pool)
        .await
        .context("the backup is back, but could not be brought up to date")?;
    let details = json!({ "backup": backup.name(), "created_at": manifest.created_at });
    let by = audit::Author::only("operator");
    audit::record(&mut conn, by, "backup.restored", None, details).await?;
    Ok(Restored {
        documents: manifest.documents,
        files,
    })
}

fn check_version(made_by: &str, migration: Option<i64>) -> anyhow::Result<()> {
    let own = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let made_by =
        Version::parse(made_by).context("the backup does not say which version made it")?;
    let known = migration.is_some_and(|version| version <= strata_db::latest_migration(&MIGRATOR));
    ensure!(
        made_by <= own && known,
        "this backup was made by Strata {made_by}, which is newer than this one ({own}). \
         Restore it with that version or a later one"
    );
    Ok(())
}

/// `blobs/local/ab/ab…` → `local` and the file's ID.
fn blob_at(path: &str) -> Option<(&str, BlobId)> {
    let mut parts = path.strip_prefix(BLOBS)?.strip_prefix('/')?.split('/');
    let (backend, _, id) = (parts.next()?, parts.next()?, parts.next()?);
    Some((backend, BlobId(id.parse::<Uuid>().ok()?)))
}

/// What an installation has that would be lost.
struct Contents {
    accounts: i64,
    documents: i64,
    blobs: Vec<content::StoredBlob>,
}

/// `None` if there is nothing but empty tables.
async fn contents(conn: &mut PgConnection) -> anyhow::Result<Option<Contents>> {
    let mut found = Contents {
        accounts: 0,
        documents: 0,
        blobs: Vec::new(),
    };
    let mut flows = 0;
    if strata_db::migration_of(conn, SCHEMA).await?.is_some() {
        // The first version had no accounts yet.
        if exists(conn, &format!("{SCHEMA}.users")).await? {
            found.accounts = sqlx::query_scalar("SELECT count(*) FROM users WHERE NOT service")
                .fetch_one(&mut *conn)
                .await?;
        }
        found.documents = sqlx::query_scalar("SELECT count(*) FROM documents")
            .fetch_one(&mut *conn)
            .await?;
        let blobs = content::all_blobs(conn).await?;
        found.blobs = blobs.into_iter().map(|(blob, _)| blob).collect();
    }
    if exists(conn, &format!("{}.flows", SCHEMAS[1])).await? {
        flows = sqlx::query_scalar("SELECT count(*) FROM strata_workflow.flows")
            .fetch_one(&mut *conn)
            .await?;
    }
    let empty = found.accounts + found.documents + flows == 0 && found.blobs.is_empty();
    Ok((!empty).then_some(found))
}

async fn exists(conn: &mut PgConnection, table: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
        .bind(table)
        .fetch_one(conn)
        .await
}

/// Which operator key the installation belongs to, if it ever had one.
pub(super) async fn fingerprint(conn: &mut PgConnection) -> Result<Option<String>, sqlx::Error> {
    let found: Option<Option<String>> = sqlx::query_scalar(
        "SELECT value #>> '{}' FROM settings WHERE key = 'operator_key_fingerprint'",
    )
    .fetch_optional(conn)
    .await?;
    Ok(found.flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_is_newer() {
        let own = env!("CARGO_PKG_VERSION");
        let latest = strata_db::latest_migration(&MIGRATOR);
        assert!(check_version(own, Some(latest)).is_ok());
        assert!(check_version("0.0.1", Some(1)).is_ok());
        assert!(check_version("99.0.0", Some(latest)).is_err());
        assert!(check_version(own, Some(latest + 1)).is_err());
        assert!(check_version(own, None).is_err());
        assert!(check_version("unknown", Some(1)).is_err());
    }

    #[test]
    fn finds_files_by_their_path() {
        let id = Uuid::new_v4();
        let path = format!("blobs/local/ab/{id}");
        let (backend, blob) = blob_at(&path).unwrap();
        assert_eq!((backend, blob.0), ("local", id));
        assert!(blob_at("manifest.json").is_none());
        assert!(blob_at("blobs/local/ab/notes.txt").is_none());
    }
}
