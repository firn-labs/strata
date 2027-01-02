//! Backups: made while the server runs, checked, and brought back (STORE-08).
//!
//! They need `pg_dump`, `pg_restore`, and `psql`, at least as new as the
//! database.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::Server;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use strata_common::BackendLocation;
use strata_server::backup::{self, Backup, Backups, Schedule};
use strata_server::{AppState, MIGRATOR, OperatorKey, SCHEMA, StorageBackend};
use strata_storage::LocalFsProvider;
use tempfile::TempDir;

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// An installation: a database, a directory with files, and one for backups.
struct Installation {
    url: String,
    dir: TempDir,
    pool: PgPool,
}

impl Installation {
    /// Like the real one, it has its tables in a schema of its own.
    async fn new(pool: PgPool) -> Self {
        let name: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;
        let mut url = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
        url.set_path(&name);
        let pool = strata_db::connect(url.as_str(), SCHEMA, &MIGRATOR)
            .await
            .unwrap();
        let installation = Self {
            url: url.into(),
            dir: tempfile::tempdir().unwrap(),
            pool,
        };
        assert!(
            installation
                .state(KEY)
                .operator_key_matches()
                .await
                .unwrap()
        );
        installation
    }

    fn blobs(&self) -> PathBuf {
        self.dir.path().join("blobs")
    }

    fn state(&self, key: &str) -> AppState {
        let backend = StorageBackend {
            name: "local".into(),
            location: BackendLocation::Internal,
            provider: Arc::new(LocalFsProvider::new(self.blobs())),
        };
        let key = OperatorKey::from_hex(key).unwrap();
        AppState::with_storage(self.pool.clone(), vec![backend], key)
    }

    fn backups(&self) -> Backups {
        Backups {
            dir: self.dir.path().join("backups"),
            database_url: self.url.clone(),
            schedule: None,
        }
    }

    async fn server(&self) -> Server {
        common::serve(&self.pool, self.state(KEY)).await
    }

    async fn back_up(&self) -> Backup {
        let made = backup::create(&self.state(KEY), &self.backups(), false).await;
        made.unwrap()
    }

    async fn restore(&self, backup: &Backup, replace: bool) -> anyhow::Result<()> {
        let state = self.state(KEY);
        let restored = backup::restore(&state, &self.backups(), backup, replace).await?;
        assert_eq!(restored.documents, backup.manifest.documents);
        Ok(())
    }

    /// Lose everything but the backups.
    async fn destroy(&self) {
        sqlx::raw_sql(
            "DROP SCHEMA strata_server CASCADE; DROP SCHEMA IF EXISTS strata_workflow CASCADE",
        )
        .execute(&self.pool)
        .await
        .unwrap();
        std::fs::remove_dir_all(self.blobs()).unwrap();
    }
}

async fn ok(server: &Server, method: &str, uri: &str, body: Value) -> Value {
    let (status, answer) = server.send("alice", method, uri, body).await;
    assert!(status.is_success(), "{method} {uri}: {status} {answer}");
    answer
}

/// The content of a version, or the status if there is none.
async fn content(server: &Server, document: &str, version: i32) -> Result<String, StatusCode> {
    let request = Request::get(format!("/documents/{document}/versions/{version}/content"))
        .header(common::USER, "alice")
        .body(Body::empty())
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    if !response.status().is_success() {
        return Err(response.status());
    }
    let body = response.into_body().collect().await;
    let bytes = body
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .to_bytes();
    Ok(String::from_utf8(bytes.to_vec()).unwrap())
}

async fn upload(server: &Server, document: &str, text: &str) {
    let request = Request::put(format!("/documents/{document}/content"))
        .header(common::USER, "alice")
        .body(Body::from(text.to_owned()))
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

/// A document with a version for each of `texts`.
async fn document(server: &Server, title: &str, classification: &str, texts: &[&str]) -> String {
    let body = json!({ "title": title, "classification": classification, "keywords": ["turbine"] });
    let document = ok(server, "POST", "/documents", common::filed(body)).await;
    let id = document["id"].as_str().unwrap().to_owned();
    for text in texts {
        upload(server, &id, text).await;
    }
    id
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => found.extend(files(&path)),
            false => found.push(path),
        }
    }
    found.sort();
    found
}

#[sqlx::test(migrations = false)]
async fn what_was_destroyed_comes_back(pool: PgPool) {
    let old = Installation::new(pool).await;
    let server = old.server().await;
    let contract = document(&server, "Contract", "internal", &["first", "second"]).await;
    let secret = document(&server, "Salaries", "strictly_confidential", &["hush"]).await;
    let encrypted: Vec<bool> = sqlx::query_scalar("SELECT encrypted FROM blobs ORDER BY encrypted")
        .fetch_all(&old.pool)
        .await
        .unwrap();
    assert!(encrypted.contains(&true) && encrypted.contains(&false));
    // The engine's tables belong to the installation as well.
    sqlx::raw_sql("CREATE SCHEMA strata_workflow; CREATE TABLE strata_workflow.flows (id INT); INSERT INTO strata_workflow.flows VALUES (7)")
        .execute(&old.pool)
        .await
        .unwrap();
    let record = ok(
        &server,
        "GET",
        &format!("/documents/{contract}"),
        Value::Null,
    )
    .await;
    let stored = files(&old.blobs()).len();

    let backup = old.back_up().await;
    assert_eq!(backup.manifest.documents, 2);
    assert_eq!(backup.manifest.blobs, 3);
    assert_eq!(backup.verify().await.unwrap(), [""; 0]);
    let everything: Vec<u8> = files(&backup.path)
        .iter()
        .flat_map(|file| std::fs::read(file).unwrap())
        .collect();
    let has = |text: &str| everything.windows(text.len()).any(|w| w == text.as_bytes());
    assert!(has("second") && !has("hush") && !has(KEY));

    // Not over an installation that is in use.
    let refused = old.restore(&backup, false).await.unwrap_err();
    assert!(refused.to_string().contains("--replace"), "{refused}");

    old.destroy().await;
    old.restore(&backup, false).await.unwrap();
    let server = old.server().await;
    assert_eq!(content(&server, &contract, 1).await.unwrap(), "first");
    assert_eq!(content(&server, &contract, 2).await.unwrap(), "second");
    assert_eq!(content(&server, &secret, 1).await.unwrap(), "hush");
    let again = ok(
        &server,
        "GET",
        &format!("/documents/{contract}"),
        Value::Null,
    )
    .await;
    assert_eq!(again["updated_at"], record["updated_at"]);
    assert_eq!(files(&old.blobs()).len(), stored);
    let flow: i32 = sqlx::query_scalar("SELECT id FROM strata_workflow.flows")
        .fetch_one(&old.pool)
        .await
        .unwrap();
    assert_eq!(flow, 7);
    // Search and the protection of the audit trail are part of the database.
    let found = ok(&server, "GET", "/search?text=turbine", Value::Null).await;
    assert_eq!(found["total"], 2);
    let tampering = sqlx::query("DELETE FROM audit_log")
        .execute(&old.pool)
        .await;
    assert!(tampering.is_err());
    let (_, trail) = server
        .send("admin", "GET", "/audit?action=backup.restored", Value::Null)
        .await;
    assert_eq!(trail[0]["details"]["backup"], backup.name());
}

#[sqlx::test(migrations = false)]
async fn replacing_goes_back_to_the_backup_and_nothing_else(pool: PgPool) {
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    let early = document(&server, "Early", "internal", &["early"]).await;
    sqlx::query("UPDATE tokens SET kind = 'session' WHERE user_name = 'bob'")
        .execute(&installation.pool)
        .await
        .unwrap();
    let backup = installation.back_up().await;
    let late = document(&server, "Late", "internal", &["late"]).await;
    assert_eq!(files(&installation.blobs()).len(), 2);

    installation.restore(&backup, true).await.unwrap();
    assert_eq!(content(&server, &early, 1).await.unwrap(), "early");
    assert_eq!(
        content(&server, &late, 1).await.unwrap_err(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(files(&installation.blobs()).len(), 1);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM tokens WHERE kind = 'session'")
        .fetch_one(&installation.pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
}

#[sqlx::test(migrations = false)]
async fn a_bad_backup_changes_nothing(pool: PgPool) {
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    let id = document(&server, "Contract", "internal", &["content"]).await;

    let refusal = async |backup: &Backup, key: &str| {
        let state = installation.state(key);
        let result = backup::restore(&state, &installation.backups(), backup, true).await;
        assert_eq!(content(&server, &id, 1).await.unwrap(), "content");
        format!("{:#}", result.err().expect("must be refused"))
    };
    let blob = |backup: &Backup| files(&backup.path.join("blobs")).remove(0);

    let damaged = installation.back_up().await;
    // A copy of its own: an untouched backup may share the file.
    std::fs::remove_file(blob(&damaged)).unwrap();
    assert!(refusal(&damaged, KEY).await.contains("missing"));

    let other = installation.back_up().await;
    std::fs::write(blob(&other), "CONTENT").unwrap();
    assert!(refusal(&other, KEY).await.contains("damaged"));

    let mut good = installation.back_up().await;
    let wrong_key = "ff".repeat(32);
    assert!(refusal(&good, &wrong_key).await.contains("key"));
    good.manifest.strata_version = "99.0.0".into();
    assert!(refusal(&good, KEY).await.contains("newer"));

    // The database itself turns out to be unusable, although its checksum is
    // right: what is there must survive that.
    let good = installation.back_up().await;
    let dump = good.path.join("database.dump");
    let sums = std::fs::read_to_string(good.path.join("SHA256SUMS")).unwrap();
    let bytes = std::fs::read(&dump).unwrap();
    std::fs::write(&dump, &bytes[..bytes.len() - 200]).unwrap();
    let sum = hash(&bytes);
    let cut = hash(&bytes[..bytes.len() - 200]);
    std::fs::write(good.path.join("SHA256SUMS"), sums.replace(&sum, &cut)).unwrap();
    assert!(refusal(&good, KEY).await.contains("nothing was changed"));
}

fn blob_dir(backup: &Backup) -> PathBuf {
    backup.path.join("blobs")
}

fn hash(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(unix)]
#[sqlx::test(migrations = false)]
async fn backups_share_files_but_not_their_damage(pool: PgPool) {
    use std::os::unix::fs::MetadataExt;
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    document(&server, "Contract", "internal", &["content"]).await;
    let only = |backup: &Backup| files(&blob_dir(backup)).remove(0);
    let inode = |backup: &Backup| std::fs::metadata(only(backup)).unwrap().ino();

    let first = installation.back_up().await;
    let second = installation.back_up().await;
    assert_eq!(inode(&first), inode(&second));
    // The file goes bad, in both of them.
    std::fs::write(only(&second), "CONTENT").unwrap();
    let third = installation.back_up().await;
    assert_ne!(inode(&second), inode(&third));
    assert_eq!(third.verify().await.unwrap(), [""; 0]);

    let dir = installation.backups().dir;
    let listed = backup::list(&dir).await.unwrap();
    assert_eq!(listed.len(), 3);
    assert_eq!(
        backup::find(&dir, "latest").await.unwrap().name(),
        third.name()
    );
    assert!(backup::find(&dir, "strata-19990101T000000Z").await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_schedule_only_removes_its_own_old_backups(pool: PgPool) {
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    document(&server, "Contract", "internal", &["content"]).await;
    let by_hand = installation.back_up().await;
    let dir = installation.backups().dir;
    // Something that looks like one, and a crashed attempt.
    std::fs::create_dir(dir.join("strata-notes")).unwrap();
    std::fs::write(dir.join("strata-notes/manifest.json"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("strata-1.part/blobs")).unwrap();

    let mut backups = installation.backups();
    backups.schedule = Some(Schedule::new("02:30", "Europe/Berlin", 2).unwrap());
    let state = installation.state(KEY).backups(backups);
    let scheduled = async || {
        let all = backup::list(&dir).await.unwrap();
        let names = all.iter().filter(|b| b.manifest.scheduled);
        names.map(Backup::name).collect::<Vec<_>>()
    };
    // One was made today already.
    let today = jiff::Timestamp::now();
    backup::make_due(&state, today).await.unwrap();
    assert_eq!(scheduled().await.len(), 0);

    let day = jiff::SignedDuration::from_hours(24);
    let mut made = Vec::new();
    for n in 1..=4 {
        backup::make_due(&state, today + day * n).await.unwrap();
        made.insert(0, scheduled().await.remove(0));
    }
    assert_eq!(scheduled().await, made[..2]);
    assert!(by_hand.verify().await.unwrap().is_empty());
    assert!(dir.join("strata-notes/manifest.json").exists());
    assert!(!dir.join("strata-1.part").exists());
}

#[sqlx::test(migrations = false)]
async fn tells_what_could_not_be_backed_up(pool: PgPool) {
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    let lost = document(&server, "Lost", "internal", &["lost"]).await;
    std::fs::remove_file(files(&installation.blobs()).remove(0)).unwrap();
    let bad = document(&server, "Bad", "strictly_confidential", &["bad"]).await;
    let file = files(&installation.blobs()).remove(0);
    let mut bytes = std::fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&file, bytes).unwrap();
    document(&server, "Good", "internal", &["good"]).await;

    let backup = installation.back_up().await;
    let problems = backup.manifest.problems.join("\n");
    assert_eq!(backup.manifest.problems.len(), 2, "{problems}");
    assert!(problems.contains(&format!("{lost}: the stored file is missing")));
    assert!(problems.contains(&format!("{bad}: the stored file is damaged")));
    assert!(!problems.contains("Lost"));
    // What is there is as good as it can be.
    assert_eq!(backup.verify().await.unwrap(), [""; 0]);
}

#[sqlx::test(migrations = false)]
async fn a_backup_holds_while_people_go_on_working(pool: PgPool) {
    let installation = Installation::new(pool).await;
    let server = installation.server().await;
    for n in 0..20 {
        document(&server, &format!("Old {n}"), "internal", &["old"]).await;
    }
    let busy = tokio::spawn({
        let server = server.clone();
        async move {
            for n in 0..1_000_000 {
                let text = format!("text {n}");
                let id = document(&server, &format!("New {n}"), "internal", &[&text]).await;
                // Moves the file to another one, and deletes the first.
                let uri = format!("/documents/{id}/classification");
                ok(
                    &server,
                    "PUT",
                    &uri,
                    json!({ "to": "strictly_confidential" }),
                )
                .await;
                // And now and then the whole document goes.
                if n % 2 == 0 {
                    for status in ["in_use", "archived", "deletable"] {
                        let uri = format!("/documents/{id}/status");
                        ok(&server, "POST", &uri, json!({ "to": status })).await;
                    }
                    ok(&server, "DELETE", &format!("/documents/{id}"), Value::Null).await;
                }
            }
        }
    });
    for _ in 0..3 {
        let backup = installation.back_up().await;
        assert!(backup.manifest.problems.is_empty(), "{:?}", backup.manifest);
        assert_eq!(
            backup.manifest.blobs as i64,
            backup.manifest.documents_with_content()
        );
    }
    busy.abort();
}

trait Content {
    fn documents_with_content(&self) -> i64;
}
impl Content for backup::Manifest {
    /// Every document here has one version, except for the one that was
    /// created and is about to get it.
    fn documents_with_content(&self) -> i64 {
        self.documents - i64::from(self.documents as u64 != self.blobs)
    }
}
