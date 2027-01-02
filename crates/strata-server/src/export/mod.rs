//! Exports in an open format, readable without Strata (STORE-06). Described
//! in `docs/export-format.md`.
//!
//! There are two. The complete one is a command for the operator of the
//! server, because administrators do not automatically see every document.
//! The other is for everybody: a folder, with what they may view in it.
//!
//! An export never contains secrets: no password hashes, tokens, or keys, and
//! of connections to other systems only which ones there are.

mod archive;
mod names;

use std::io::{self, Write};
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

use anyhow::{Context, ensure};
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use strata_common::{DocumentAction, PlacementPolicy, RetentionPlan, StatusPolicy};
use strata_storage::{BlobReader, StorageError};
use tokio::sync::mpsc;
use uuid::Uuid;

use self::archive::Archive;
use self::names::{Names, extension};
use crate::access::Access;
use crate::content::{self, VersionInfo};
use crate::documents::{self, DocumentRecord};
use crate::error::ApiError;
use crate::identity::Caller;
use crate::{AppState, MIGRATOR, SCHEMA, audit, policy};

const FORMAT: &str = "strata-export";
/// Raised when a program that reads exports would have to be changed.
const FORMAT_VERSION: u32 = 1;

const README: &str = include_str!("README.txt");

/// A document with everything that is exported of it, except its content.
struct Document {
    record: DocumentRecord,
    versions: Vec<VersionInfo>,
}

/// What `document.json` says.
#[derive(Serialize)]
struct DocumentFile<'a> {
    #[serde(flatten)]
    record: &'a DocumentRecord,
    versions: Vec<VersionFile<'a>>,
    /// The file with the document's text as the search knows it.
    text: Option<Text>,
}

#[derive(Serialize)]
struct VersionFile<'a> {
    #[serde(flatten)]
    info: &'a VersionInfo,
    /// Missing if the content could not be read.
    file: Option<String>,
}

#[derive(Serialize)]
struct Text {
    file: &'static str,
    extracted_by: String,
    recognized: bool,
}

/// An entry of `documents.json`.
#[derive(Serialize)]
struct Entry {
    id: strata_common::DocumentId,
    title: String,
    folder: Option<String>,
    doc_type: Option<String>,
    /// Where it is in the export.
    path: String,
}

/// `export.json`, which comes last: with it, the export is complete.
#[derive(Debug, Serialize)]
pub struct Summary {
    pub format: &'static str,
    pub format_version: u32,
    pub strata_version: &'static str,
    pub created_at: Timestamp,
    /// The exported folder; `None` for the whole installation.
    pub folder: Option<String>,
    pub documents: usize,
    /// Content that is not in the export, although it should be.
    pub problems: Vec<String>,
}

/// The documents for which `wanted` holds, in the order of their folders.
async fn collect(
    conn: &mut PgConnection,
    below: Option<&str>,
    wanted: impl Fn(&DocumentRecord) -> bool,
) -> Result<Vec<Document>, ApiError> {
    let mut records = sqlx::query(documents::select_documents!(
        "WHERE $1::text IS NULL OR d.folder = $1 OR starts_with(d.folder, $1 || '/')
         ORDER BY d.created_at, d.id"
    ))
    .bind(below)
    .try_map(documents::from_row)
    .fetch_all(&mut *conn)
    .await?;
    records.retain(wanted);
    records.sort_by(|a, b| a.folder.cmp(&b.folder));

    let ids: Vec<Uuid> = records.iter().map(|record| record.id.0).collect();
    let mut versions = content::versions_of(conn, &ids).await?;
    Ok(records
        .into_iter()
        .map(|record| Document {
            versions: versions.remove(&record.id).unwrap_or_default(),
            record,
        })
        .collect())
}

fn pretty(value: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut text = serde_json::to_vec_pretty(value)?;
    text.push(b'\n');
    Ok(text)
}

/// Write `folders` with `documents`, then whatever `extra` there is.
async fn write<W: Write + Send + 'static>(
    state: &AppState,
    archive: &Archive<W>,
    folder: Option<String>,
    folders: &[String],
    documents: &[Document],
    extra: &[(&str, Value)],
) -> io::Result<Summary> {
    let now = strata_db::now();
    archive.add("README.txt", now, README.into()).await?;
    let mut names = Names::default();
    // First of all, so that no document takes the name of a folder.
    for path in folders {
        names.folder("documents", path);
    }
    let (mut index, mut problems) = (Vec::new(), Vec::new());
    for document in documents {
        let record = &document.record;
        let dir = match &record.folder {
            Some(folder) => names.folder("documents", folder),
            // Next to "documents", where no folder can have the same name.
            None => "unfiled".into(),
        };
        let dir = names.unique(&dir, &record.title);
        write_document(state, archive, &dir, document, &mut problems).await?;
        index.push(Entry {
            id: record.id,
            title: record.title.clone(),
            folder: record.folder.clone(),
            doc_type: record.doc_type.clone(),
            path: dir,
        });
    }
    archive.add("documents.json", now, pretty(&index)?).await?;
    for (name, value) in extra {
        archive.add(name, now, pretty(value)?).await?;
    }
    if !problems.is_empty() {
        let text = format!(
            "This could not be exported, because the stored content is missing or damaged:\n\n{}\n",
            problems.join("\n")
        );
        archive.add("PROBLEMS.txt", now, text.into()).await?;
    }
    Ok(Summary {
        format: FORMAT,
        format_version: FORMAT_VERSION,
        strata_version: env!("CARGO_PKG_VERSION"),
        created_at: now,
        folder,
        documents: index.len(),
        problems,
    })
}

async fn write_document<W: Write + Send + 'static>(
    state: &AppState,
    archive: &Archive<W>,
    dir: &str,
    document: &Document,
    problems: &mut Vec<String>,
) -> io::Result<()> {
    let record = &document.record;
    let mut versions = Vec::new();
    for info in &document.versions {
        let name = format!("v{}.{}", info.version, extension(&info.content_type));
        let file = match readable(state, record, info.version).await {
            Ok(mut content) => {
                let compress = ["text/", "application/json", "application/xml"]
                    .iter()
                    .any(|start| info.content_type.starts_with(start));
                let path = format!("{dir}/{name}");
                archive
                    .copy(&path, info.created_at, compress, &mut content)
                    .await?;
                Some(name)
            }
            Err(error) => {
                tracing::error!(document = %record.id, version = info.version, %error, "cannot export");
                problems.push(format!("{dir}: version {}", info.version));
                None
            }
        };
        versions.push(VersionFile { info, file });
    }
    let text: Option<(String, String, bool)> = sqlx::query_as(
        "SELECT text, extracted_by, recognized FROM document_texts WHERE document = $1",
    )
    .bind(record.id.0)
    .fetch_optional(&state.pool)
    .await
    .map_err(io::Error::other)?;
    let text = match text {
        Some((text, extracted_by, recognized)) => {
            let path = format!("{dir}/text.txt");
            archive.add(&path, record.updated_at, text.into()).await?;
            Some(Text {
                file: "text.txt",
                extracted_by,
                recognized,
            })
        }
        None => None,
    };
    let file = DocumentFile {
        record,
        versions,
        text,
    };
    let path = format!("{dir}/document.json");
    archive.add(&path, record.updated_at, pretty(&file)?).await
}

/// The content of a version, read once already: in the middle of a ZIP file
/// it would be too late to find out that it is damaged.
async fn readable(
    state: &AppState,
    record: &DocumentRecord,
    version: i32,
) -> Result<BlobReader, ApiError> {
    let open = async || {
        let mut conn = state.pool.acquire().await?;
        let blob = content::find_blob(&mut conn, record.id, version).await?;
        drop(conn);
        content::open(state, record.id, &blob).await
    };
    let mut first = match open().await {
        // A reclassification may have moved it just now.
        Err(ApiError::Storage(StorageError::NotFound(_))) => open().await?,
        opened => opened?,
    };
    tokio::io::copy(&mut first, &mut tokio::io::sink())
        .await
        .map_err(StorageError::Io)?;
    open().await
}

/// `GET /folders/{id}/export` — a ZIP file with everything in the folder and
/// below that the caller may view.
///
/// It is made while it is being downloaded. If something goes wrong, the
/// download breaks off.
pub async fn folder(
    State(state): State<Arc<AppState>>,
    caller: Caller,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    let actor = caller.actor();
    let missing = || ApiError::FolderNotFound(id.to_string());
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await?;
    let path: String = sqlx::query_scalar("SELECT path FROM folders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(missing)?;
    let access = Access::everywhere(&mut tx, &actor).await?;
    let documents = collect(&mut tx, Some(&path), |record| {
        access.allows(record, DocumentAction::View)
    })
    .await?;
    let mut folders: Vec<String> = sqlx::query_scalar(
        "SELECT path FROM folders WHERE path = $1 OR starts_with(path, $1 || '/')",
    )
    .bind(&path)
    .fetch_all(&mut *tx)
    .await?;
    folders.retain(|path| access.folder_level(path).is_some());
    folders.sort();
    if folders.is_empty() && documents.is_empty() && !caller.identity.administrator {
        return Err(missing());
    }
    for document in &documents {
        let details = json!({ "export": id, "versions": document.versions.len() });
        let record = &document.record;
        audit::record_read(&mut tx, &actor, "content.read", record, details).await?;
    }
    let details = json!({ "folder": path, "documents": documents.len() });
    audit::record(&mut tx, &actor, "export.created", Some(id), details).await?;
    tx.commit().await?;

    let (sender, receiver) = mpsc::channel::<io::Result<Bytes>>(4);
    let failed = sender.clone();
    tokio::spawn(async move {
        let archive = Archive::new(Download(sender));
        let extra = [("folders.json", json!(folders))];
        let result = async {
            let folder = Some(path);
            let summary = write(&state, &archive, folder, &folders, &documents, &extra).await?;
            let now = summary.created_at;
            archive.add("export.json", now, pretty(&summary)?).await
        }
        .await;
        if let Err(error) = archive.finish(result).await {
            tracing::warn!(%error, "an export broke off");
            // Without this, the download would look complete.
            failed.send(Err(error)).await.ok();
        }
    });
    let pieces = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|piece| (piece, receiver))
    });
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"strata-export.zip\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(pieces),
    ))
}

/// Passes what is written on to whoever is downloading.
struct Download(mpsc::Sender<io::Result<Bytes>>);

impl Write for Download {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let piece = Ok(Bytes::copy_from_slice(data));
        let gone = |_| io::Error::other("the client hung up");
        self.0.blocking_send(piece).map_err(gone)?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Export the whole installation into a new ZIP file in `dir`.
pub async fn complete(state: &AppState, dir: &FilePath) -> anyhow::Result<(PathBuf, Summary)> {
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    ensure!(
        strata_db::migration_of(&mut tx, SCHEMA).await?
            == Some(strata_db::latest_migration(&MIGRATOR)),
        "the database is not the one of this version; start the server once, which upgrades it"
    );
    let documents = collect(&mut tx, None, |_| true).await?;
    let mut folders: Vec<String> = sqlx::query_scalar("SELECT path FROM folders")
        .fetch_all(&mut *tx)
        .await?;
    folders.sort();
    let extra = installation(&mut tx).await?;
    tx.commit().await?;

    tokio::fs::create_dir_all(dir)
        .await
        .with_context(|| format!("cannot create {}", dir.display()))?;
    let now = strata_db::now();
    let name = format!("export-{}.zip", now.strftime("%Y%m%dT%H%M%SZ"));
    let (path, part) = (dir.join(&name), dir.join(format!("{name}.part")));
    let file = tokio::fs::File::create_new(&part)
        .await
        .with_context(|| format!("cannot write to {}", dir.display()))?;
    let archive = Archive::new(io::BufWriter::new(file.into_std().await));
    let mut summary = None;
    let result = async {
        let written = write(state, &archive, None, &folders, &documents, &extra).await?;
        write_audit(state, &archive, now).await?;
        archive.add("export.json", now, pretty(&written)?).await?;
        summary = Some(written);
        Ok(())
    }
    .await;
    let finished = async {
        let file = archive.finish(result).await?;
        file.into_inner()
            .map_err(|error| error.into_error())?
            .sync_all()?;
        tokio::fs::rename(&part, &path).await
    }
    .await;
    if let Err(error) = finished {
        tokio::fs::remove_file(&part).await.ok();
        return Err(error).context("cannot write the export");
    }
    let summary = summary.context("the export is not complete")?;

    let details = json!({
        "file": name,
        "documents": summary.documents,
        "problems": summary.problems.len(),
    });
    let mut conn = state.pool.acquire().await?;
    let by = audit::Author::only("operator");
    audit::record(&mut conn, by, "export.created", None, details).await?;
    Ok((path, summary))
}

/// What there is besides documents. Columns are named one by one: what is
/// added to these tables later does not get out by itself.
async fn installation(conn: &mut PgConnection) -> anyhow::Result<Vec<(&'static str, Value)>> {
    let queries = [
        (
            "folders.json",
            "SELECT jsonb_build_object('id', id, 'path', path, 'access', access,
                 'doc_types', doc_types, 'created_by', created_by, 'created_at', created_at)
             FROM folders ORDER BY path",
        ),
        (
            "document-types.json",
            "SELECT jsonb_build_object('name', name, 'fields', fields, 'created_at', created_at)
             FROM document_types ORDER BY name",
        ),
        (
            "users.json",
            "SELECT jsonb_build_object('name', name, 'display_name', display_name,
                 'email', email, 'administrator', administrator, 'disabled', disabled,
                 'created_at', created_at)
             FROM users WHERE NOT service ORDER BY name",
        ),
        (
            "groups.json",
            "SELECT jsonb_build_object('name', g.name, 'created_at', g.created_at, 'members',
                 ARRAY(SELECT user_name FROM group_members WHERE group_name = g.name ORDER BY 1))
             FROM groups g ORDER BY g.name",
        ),
        (
            "dossiers.json",
            "SELECT jsonb_build_object('id', d.id, 'name', d.name, 'owner', d.owner,
                 'metadata', d.metadata, 'acl', d.acl, 'created_at', d.created_at,
                 'updated_at', d.updated_at, 'entries', COALESCE((
                     SELECT jsonb_agg(jsonb_build_object('id', e.id, 'reference', e.reference,
                         'added_by', e.added_by, 'added_at', e.added_at, 'note', e.note,
                         'access', e.access) ORDER BY e.seq)
                     FROM dossier_entries e WHERE e.dossier = d.id), '[]'))
             FROM dossiers d ORDER BY d.created_at, d.id",
        ),
        (
            "deletions.json",
            "SELECT certificate FROM deletions ORDER BY seq",
        ),
        (
            // An address may have a secret in it, too.
            "connections.json",
            "SELECT jsonb_build_object('name', name, 'host', substring(url FROM '^[a-z]+://(?:[^/@]*@)?([^/?#]+)'),
                 'private_network', private_network, 'access', access, 'secret_headers', secrets)
             FROM connections ORDER BY name",
        ),
    ];
    let mut files = Vec::new();
    for (name, query) in queries {
        let rows: Vec<Value> = sqlx::query_scalar(query).fetch_all(&mut *conn).await?;
        files.push((name, Value::Array(rows)));
    }
    let policies = json!({
        "status": policy::current::<StatusPolicy>(&mut *conn).await?,
        "placement": policy::current::<PlacementPolicy>(&mut *conn).await?,
        "retention": policy::current::<RetentionPlan>(&mut *conn).await?,
    });
    files.push(("policies.json", policies));
    // The engine offers this view for exactly this purpose. There is none if
    // it never ran.
    let engine: bool =
        sqlx::query_scalar("SELECT to_regclass('strata_workflow.exported_flows') IS NOT NULL")
            .fetch_one(&mut *conn)
            .await?;
    if engine {
        let (flows, settings): (Value, Value) =
            sqlx::query_as("SELECT flows, settings FROM strata_workflow.exported_flows")
                .fetch_one(conn)
                .await?;
        files.push(("flows.json", flows));
        files.push(("flow-settings.json", settings));
    }
    Ok(files)
}

/// The audit trail, one entry per line.
async fn write_audit<W: Write + Send + 'static>(
    state: &AppState,
    archive: &Archive<W>,
    now: Timestamp,
) -> io::Result<()> {
    let pages = futures_util::stream::try_unfold(0_i64, |after| async move {
        let entries: Vec<(i64, String)> = sqlx::query_as(
            "SELECT seq, jsonb_strip_nulls(jsonb_build_object('seq', seq, 'at', at,
                 'actor', actor, 'via', via, 'run', run, 'action', action,
                 'subject', subject, 'details', CASE action
                     -- An address may have a secret in it.
                     WHEN 'connection.set' THEN details - 'url' ELSE details END))::text
             FROM audit_log WHERE seq > $1 ORDER BY seq LIMIT 1000",
        )
        .bind(after)
        .fetch_all(&state.pool)
        .await
        .map_err(io::Error::other)?;
        let Some((last, _)) = entries.last() else {
            return Ok::<_, io::Error>(None);
        };
        let last = *last;
        let lines: String = entries.into_iter().map(|(_, entry)| entry + "\n").collect();
        Ok(Some((Bytes::from(lines), last)))
    });
    let mut reader = tokio_util::io::StreamReader::new(Box::pin(pages));
    archive.copy("audit.jsonl", now, true, &mut reader).await
}
