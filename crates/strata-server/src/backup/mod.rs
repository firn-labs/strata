//! Backups: the database and the stored files as one consistent state
//! (STORE-08). Described for operators in `docs/operations.md`.
//!
//! A backup is a directory:
//!
//! - `manifest.json`: what it is and where it comes from, see [`Manifest`].
//! - `database.dump`: both services' schemas, as `pg_dump` writes them.
//! - `blobs/<backend>/<ab>/<id>`: content exactly as it is stored, which
//!   means encrypted where it is encrypted there.
//! - `SHA256SUMS`: checksums of all of these, readable by `sha256sum -c`.
//!
//! Files that an earlier backup has as well are linked, not copied, so a
//! backup every night costs little more than what was added during the day.
//! Each one is still complete by itself.
//!
//! The operator key is not part of a backup. Somebody who finds both would
//! have everything; somebody who loses the key has lost what it encrypts.

mod create;
mod database;
mod restore;
mod schedule;

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail, ensure};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tokio::fs;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::crypto::hex;

pub use create::create;
pub use restore::{Restored, restore};
pub(crate) use schedule::failure;
pub use schedule::{Schedule, ScheduleView, make_backups, make_due};

const FORMAT: &str = "strata-backup";
/// Raised when older versions of Strata could not restore what this one
/// writes.
const FORMAT_VERSION: u32 = 1;

const MANIFEST: &str = "manifest.json";
const DUMP: &str = "database.dump";
const SUMS: &str = "SHA256SUMS";
const BLOBS: &str = "blobs";

/// The schemas that make up an installation. A backup treats the database as
/// a whole; nothing else here looks into the schema of another service.
const SCHEMAS: [&str; 2] = [crate::SCHEMA, "strata_workflow"];

/// Where backups go, and when they are made.
pub struct Backups {
    pub dir: PathBuf,
    /// For `pg_dump`, which makes a connection of its own.
    pub database_url: String,
    pub schedule: Option<Schedule>,
}

/// What a backup is, as `manifest.json` says.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    /// The version of Strata that made it.
    pub strata_version: String,
    pub created_at: Timestamp,
    /// Made by the schedule, which also removes it at some point.
    pub scheduled: bool,
    /// The newest migration of each schema.
    pub migrations: BTreeMap<String, i64>,
    /// Tells which key is needed, without revealing it.
    pub operator_key_fingerprint: String,
    pub documents: i64,
    /// Stored files and their size in bytes.
    pub blobs: u64,
    pub bytes: u64,
    /// Content that was missing or damaged already when the backup was made.
    pub problems: Vec<String>,
}

/// A finished backup.
#[derive(Debug, Clone)]
pub struct Backup {
    pub path: PathBuf,
    pub manifest: Manifest,
}

impl Backup {
    pub fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub async fn open(path: &Path) -> anyhow::Result<Self> {
        let text = fs::read(path.join(MANIFEST))
            .await
            .with_context(|| format!("{} is not a backup", path.display()))?;
        #[derive(Deserialize)]
        struct Kind {
            format: String,
            format_version: u32,
        }
        let kind: Kind = serde_json::from_slice(&text).context("its manifest is damaged")?;
        ensure!(kind.format == FORMAT, "this is not a backup of Strata");
        ensure!(
            kind.format_version <= FORMAT_VERSION,
            "this backup was made by a newer version of Strata; restore it with that version"
        );
        Ok(Self {
            path: path.to_owned(),
            manifest: serde_json::from_slice(&text).context("its manifest is damaged")?,
        })
    }

    /// The checksum of every file, by its path in the backup.
    async fn sums(&self) -> anyhow::Result<BTreeMap<String, String>> {
        let text = fs::read_to_string(self.path.join(SUMS))
            .await
            .context("its list of checksums cannot be read")?;
        text.lines()
            .map(|line| {
                let (sum, path) = line.split_once("  ").context("damaged checksums")?;
                // A backup may come from anywhere, and must not lead us
                // outside of it.
                let inside = Path::new(path)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)));
                ensure!(inside && !path.is_empty(), "damaged checksums");
                Ok((path.to_owned(), sum.to_owned()))
            })
            .collect()
    }

    /// Read everything and compare it with the checksums. Returns what is
    /// wrong.
    pub async fn verify(&self) -> anyhow::Result<Vec<String>> {
        let sums = self.sums().await?;
        let mut problems = Vec::new();
        for needed in [MANIFEST, DUMP] {
            if !sums.contains_key(needed) {
                problems.push(format!("{needed}: has no checksum"));
            }
        }
        let blobs = sums.keys().filter(|path| path.starts_with(BLOBS)).count();
        if blobs as u64 != self.manifest.blobs {
            problems.push(format!(
                "{SUMS}: has {blobs} stored files instead of {}",
                self.manifest.blobs
            ));
        }
        for (path, sum) in sums {
            match hash_file(&self.path.join(&path)).await {
                Ok(actual) if actual == sum => {}
                Ok(_) => problems.push(format!("{path}: damaged")),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    problems.push(format!("{path}: missing"));
                }
                Err(error) => problems.push(format!("{path}: {error}")),
            }
        }
        Ok(problems)
    }
}

/// The finished backups in `dir`, newest first.
pub async fn list(dir: &Path) -> anyhow::Result<Vec<Backup>> {
    let mut entries = match fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", dir.display())),
    };
    let mut backups = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("strata-") || name.ends_with(PART) {
            continue;
        }
        // Whatever else is there is none of our business.
        if let Ok(backup) = Backup::open(&entry.path()).await {
            backups.push(backup);
        }
    }
    backups.sort_by_key(|backup| std::cmp::Reverse(backup.manifest.created_at));
    Ok(backups)
}

/// The backup somebody means by `name`: one in `dir`, the `latest` there, or
/// a path.
pub async fn find(dir: &Path, name: &str) -> anyhow::Result<Backup> {
    if name == "latest" {
        return list(dir)
            .await?
            .into_iter()
            .next()
            .with_context(|| format!("there is no backup in {}", dir.display()));
    }
    // An absolute path replaces `dir`.
    Backup::open(&dir.join(name)).await
}

/// Ends the names of backups that are still being made.
const PART: &str = ".part";

/// Remove a backup, finished or not. Only what belongs to one is deleted; if
/// somebody put other files there, they stay, and so does the directory.
async fn remove(path: &Path) -> std::io::Result<()> {
    let absent = |error: std::io::Error| match error.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    };
    // Without its manifest it no longer counts as a backup, should this be
    // interrupted.
    for file in [MANIFEST, SUMS, DUMP] {
        fs::remove_file(path.join(file)).await.or_else(absent)?;
    }
    fs::remove_dir_all(path.join(BLOBS)).await.or_else(absent)?;
    fs::remove_dir(path).await
}

/// Keeps others from making or restoring a backup at the same time, for as
/// long as it is not dropped.
async fn lock(pool: &PgPool) -> anyhow::Result<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = pool.begin().await?;
    let free: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtext('strata.backup'))")
            .fetch_one(&mut *tx)
            .await?;
    if !free {
        bail!("another backup is being made or restored right now");
    }
    Ok(tx)
}

/// Pass everything on and tell the number of bytes and their checksum.
async fn copy(
    from: &mut (impl AsyncRead + Unpin + ?Sized),
    to: &mut (impl AsyncWrite + Unpin + ?Sized),
) -> std::io::Result<(u64, String)> {
    let mut buffer = vec![0; 256 * 1024];
    let (mut size, mut hasher) = (0, Sha256::new());
    loop {
        let n = from.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        to.write_all(&buffer[..n]).await?;
        size += n as u64;
    }
    to.flush().await?;
    Ok((size, hex(&hasher.finalize())))
}

async fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path).await?;
    Ok(copy(&mut file, &mut tokio::io::sink()).await?.1)
}
