//! Making a backup while everybody goes on working.
//!
//! The database is written down as of one moment. Files are never changed
//! once they are stored, so those that the database mentions at that moment
//! can be copied at leisure, before or after. Only a file that is deleted
//! in between could be missing. Most files are therefore copied first; then
//! the moment is chosen, and the few that came in meanwhile follow. If
//! something was deleted during that, another moment is chosen.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use serde_json::json;
use sqlx::PgConnection;
use strata_common::{BlobId, DocumentId};
use strata_storage::StorageError;
use tokio::fs;

use super::database::Tools;
use super::{
    BLOBS, Backup, Backups, DUMP, FORMAT, FORMAT_VERSION, MANIFEST, Manifest, PART, SCHEMAS, SUMS,
};
use crate::content::{self, StoredBlob};
use crate::{AppState, MIGRATOR, SCHEMA, audit, placement};

/// How often to choose another moment because files were deleted.
const ATTEMPTS: usize = 5;

/// Make a backup. It may have `problems` with single documents, if their
/// content was missing or damaged already.
///
/// Works on the database of an older version as well, without changing it, so
/// that a new version can make the backup before its own upgrade.
pub async fn create(
    state: &AppState,
    backups: &Backups,
    scheduled: bool,
) -> anyhow::Result<Backup> {
    let _lock = super::lock(&state.pool).await?;
    let mut conn = state.pool.acquire().await?;
    let Some(migration) = strata_db::migration_of(&mut conn, SCHEMA).await? else {
        bail!("there is nothing to back up yet: this database has never been used by Strata");
    };
    let fingerprint = super::restore::fingerprint(&mut conn).await?;
    ensure!(
        fingerprint.as_deref() == Some(state.operator_key.fingerprint()),
        "STRATA_OPERATOR_KEY is not the key of this installation"
    );
    drop(conn);

    fs::create_dir_all(&backups.dir)
        .await
        .with_context(|| format!("cannot create {}", backups.dir.display()))?;
    remove_unfinished(&backups.dir).await?;
    let created_at = strata_db::now();
    let name = free_name(&backups.dir, created_at).await?;
    let unfinished = Unfinished(Some(backups.dir.join(format!("{name}{PART}"))));
    let part = unfinished.path();
    fs::create_dir(part)
        .await
        .with_context(|| format!("cannot write to {}", backups.dir.display()))?;

    let previous = super::list(&backups.dir).await?.into_iter().find(|old| {
        old.manifest.problems.is_empty()
            && old.manifest.operator_key_fingerprint == state.operator_key.fingerprint()
    });
    let mut copies = Copies {
        state,
        part,
        previous: match previous {
            Some(backup) => backup.sums().await.ok().map(|sums| (backup.path, sums)),
            None => None,
        },
        done: HashMap::new(),
    };
    let everything = stored(&mut *state.pool.acquire().await?).await?;
    copies.add(&everything).await?;

    let tools = Tools::new(&backups.database_url)?;
    let mut counted = None;
    for _ in 0..ATTEMPTS {
        let mut tx = state.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let snapshot: String = sqlx::query_scalar("SELECT pg_export_snapshot()")
            .fetch_one(&mut *tx)
            .await?;
        let blobs = stored(&mut tx).await?;
        if !copies.add(&blobs).await? {
            continue;
        }
        tools.dump(&snapshot, &part.join(DUMP)).await?;
        let documents: i64 = sqlx::query_scalar("SELECT count(*) FROM documents")
            .fetch_one(&mut *tx)
            .await?;
        let mut migrations = BTreeMap::new();
        for schema in SCHEMAS {
            if let Some(version) = strata_db::migration_of(&mut tx, schema).await? {
                migrations.insert(schema.to_owned(), version);
            }
        }
        // What was deleted since the first copies must not live on here.
        copies.keep_only(&blobs).await?;
        counted = Some((documents, migrations));
        break;
    }
    let (documents, migrations) = counted
        .context("documents kept being deleted while the backup was made; try again later")?;

    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        strata_version: env!("CARGO_PKG_VERSION").into(),
        created_at,
        scheduled,
        migrations,
        operator_key_fingerprint: state.operator_key.fingerprint().into(),
        documents,
        blobs: copies.done.values().filter(|c| c.sum.is_some()).count() as u64,
        bytes: copies.done.values().map(|copy| copy.size).sum(),
        problems: copies.problems(),
    };
    fs::write(part.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?).await?;
    let mut sums: Vec<(String, String)> = copies
        .done
        .into_values()
        .filter_map(|copy| Some((copy.path, copy.sum?)))
        .collect();
    for file in [MANIFEST, DUMP] {
        sums.push((file.into(), super::hash_file(&part.join(file)).await?));
    }
    sums.sort();
    let lines: String = sums
        .iter()
        .map(|(path, sum)| format!("{sum}  {path}\n"))
        .collect();
    fs::write(part.join(SUMS), lines).await?;
    // A backup counts once it would also survive a power failure.
    flush(part).await?;
    let path = backups.dir.join(&name);
    fs::rename(part, &path).await?;
    unfinished.keep();
    flush(&path).await?;

    if migration == strata_db::latest_migration(&MIGRATOR) {
        let details = json!({
            "backup": name,
            "scheduled": scheduled,
            "documents": manifest.documents,
            "problems": manifest.problems.len(),
        });
        let mut conn = state.pool.acquire().await?;
        let by = audit::Author::only("operator");
        audit::record(&mut conn, by, "backup.created", None, details).await?;
    }
    Ok(Backup { path, manifest })
}

/// Every stored file the database knows, with the document it belongs to.
async fn stored(conn: &mut PgConnection) -> anyhow::Result<Vec<(StoredBlob, Option<DocumentId>)>> {
    Ok(content::all_blobs(conn).await?)
}

/// What became of one file.
struct Copied {
    path: String,
    size: u64,
    /// Missing if there is nothing to copy.
    sum: Option<String>,
    problem: Option<String>,
}

struct Copies<'a> {
    state: &'a AppState,
    part: &'a Path,
    /// An earlier backup and its checksums.
    previous: Option<(PathBuf, BTreeMap<String, String>)>,
    done: HashMap<BlobId, Copied>,
}

impl Copies<'_> {
    /// Copy those of `blobs` that are not here yet. Returns whether all of
    /// them still existed.
    async fn add(&mut self, blobs: &[(StoredBlob, Option<DocumentId>)]) -> anyhow::Result<bool> {
        let mut complete = true;
        for (blob, document) in blobs {
            if self.done.contains_key(&blob.id) {
                continue;
            }
            match self.one(blob, *document).await? {
                Some(copied) => {
                    self.done.insert(blob.id, copied);
                }
                None => complete = false,
            }
        }
        Ok(complete)
    }

    /// `None` if the file was deleted in the meantime.
    async fn one(
        &self,
        blob: &StoredBlob,
        document: Option<DocumentId>,
    ) -> anyhow::Result<Option<Copied>> {
        let id = blob.id.to_string();
        let path = format!("{BLOBS}/{}/{}/{id}", blob.backend, &id[..2]);
        let about = match document {
            Some(document) => format!("document {document}"),
            None => format!("file {id}"),
        };
        let target = self.part.join(&path);
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir).await?;
        }
        let provider = &placement::backend_named(self.state, &blob.backend)?.provider;
        let mut stored = match provider.get(blob.id).await {
            Ok(stored) => stored,
            Err(StorageError::NotFound(_)) => {
                // Whoever is deleting the document right now holds its lock,
                // and removes the file first. Wait for them.
                sqlx::query("SELECT 1 FROM documents WHERE id = $1 FOR SHARE")
                    .bind(document.map(|document| document.0))
                    .execute(&self.state.pool)
                    .await?;
                let wanted: bool =
                    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM blobs WHERE id = $1)")
                        .bind(blob.id.0)
                        .fetch_one(&self.state.pool)
                        .await?;
                return Ok(wanted.then(|| Copied {
                    path,
                    size: 0,
                    sum: None,
                    problem: Some(format!("{about}: the stored file is missing")),
                }));
            }
            Err(error) => return Err(error).with_context(|| format!("cannot read {about}")),
        };

        if let Some((sum, size)) = self.link(&path, &target).await {
            return Ok(Some(Copied {
                path,
                size,
                sum: Some(sum),
                problem: None,
            }));
        }
        let mut file = fs::File::create(&target).await?;
        let (size, sum) = super::copy(&mut stored, &mut file)
            .await
            .with_context(|| format!("cannot copy {about}"))?;
        drop(file);
        // Whether the copy is any good shows when it is read the way the
        // server does.
        let intact = match content::open_from(
            &self.state.operator_key,
            document.unwrap_or(DocumentId(blob.id.0)),
            blob,
            Box::pin(fs::File::open(&target).await?),
        )
        .await
        {
            Ok(mut plain) => super::copy(&mut plain, &mut tokio::io::sink())
                .await
                .is_ok(),
            Err(_) => false,
        };
        Ok(Some(Copied {
            path,
            size,
            sum: Some(sum),
            problem: (!intact).then(|| format!("{about}: the stored file is damaged")),
        }))
    }

    /// Use the file of an earlier backup, if it is still what it was.
    async fn link(&self, path: &str, target: &Path) -> Option<(String, u64)> {
        let (dir, sums) = self.previous.as_ref()?;
        let sum = sums.get(path)?;
        let before = dir.join(path);
        if super::hash_file(&before).await.ok()? != *sum {
            return None;
        }
        // Not every file system can do it, and some limit the number.
        fs::hard_link(&before, target).await.ok()?;
        Some((sum.clone(), fs::metadata(target).await.ok()?.len()))
    }

    async fn keep_only(
        &mut self,
        blobs: &[(StoredBlob, Option<DocumentId>)],
    ) -> anyhow::Result<()> {
        let wanted: HashSet<BlobId> = blobs.iter().map(|(blob, _)| blob.id).collect();
        for (_, copied) in self.done.extract_if(|id, _| !wanted.contains(id)) {
            if copied.sum.is_some() {
                fs::remove_file(self.part.join(copied.path)).await?;
            }
        }
        Ok(())
    }

    fn problems(&self) -> Vec<String> {
        let mut problems: Vec<_> = self
            .done
            .values()
            .filter_map(|c| c.problem.clone())
            .collect();
        problems.sort();
        problems
    }
}

/// Removes what there is of a backup that did not get finished.
struct Unfinished(Option<PathBuf>);

impl Unfinished {
    fn path(&self) -> &Path {
        self.0.as_deref().expect("set until it is kept")
    }

    fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Backups that were interrupted by a crash. Nobody else is making one: we
/// hold the lock.
async fn remove_unfinished(dir: &Path) -> anyhow::Result<()> {
    let mut entries = fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("strata-") && name.ends_with(PART) {
            super::remove(&entry.path())
                .await
                .with_context(|| format!("cannot remove {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// `strata-20270102T140110Z`, or with a number if that exists.
async fn free_name(dir: &Path, at: jiff::Timestamp) -> std::io::Result<String> {
    let base = format!("strata-{}", at.strftime("%Y%m%dT%H%M%SZ"));
    let mut name = base.clone();
    for n in 2.. {
        if !fs::try_exists(dir.join(&name)).await? {
            break;
        }
        name = format!("{base}-{n}");
    }
    Ok(name)
}

/// Have everything on the same medium as `path` written to it.
async fn flush(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let dir = std::fs::File::open(path)?;
        tokio::task::spawn_blocking(move || rustix::fs::syncfs(&dir)).await??;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = path;
    Ok(())
}
