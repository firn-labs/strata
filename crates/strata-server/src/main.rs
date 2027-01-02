//! Strata core API server.
//!
//! Owns the storage abstraction and the system-of-record concerns:
//! documents, metadata, versioning, permissions, audit log, retention,
//! and search indexing. The workflow engine and the frontend talk to
//! this service over its HTTP API — nothing else touches storage.
//!
//! All routes and behavior live in the library (`lib.rs`); this binary
//! only reads the configuration and binds the listener.
//!
//! With arguments, it does one thing and ends; see [`USAGE`].

use std::sync::Arc;

use anyhow::Context;
use strata_common::BackendLocation;
use strata_server::backup::{self, Backups, Schedule};
use strata_server::export;
use strata_server::{
    AppState, DEFAULT_MAX_UPLOAD_BYTES, DEFAULT_PUBLIC_URL, MIGRATOR, MailConfig, MailEncryption,
    MailLanguage, OperatorKey, SCHEMA, SERVICE, SsoConfig, StorageBackend, Tesseract, app,
};
use strata_storage::LocalFsProvider;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve().await,
        ["reset-password", user] => {
            let password = strata_server::reset_password(&connect().await?, user).await?;
            println!("New password of {user}: {password}");
            Ok(())
        }
        ["backup"] => make_backup().await,
        ["backups"] => list_backups().await,
        ["export"] => export_everything().await,
        ["verify", name] => verify_backup(name).await,
        ["restore", name] => restore_backup(name, false).await,
        ["restore", name, "--replace"] | ["restore", "--replace", name] => {
            restore_backup(name, true).await
        }
        _ => anyhow::bail!("{USAGE}"),
    }
}

const USAGE: &str = "\
usage: strata-server                             run the server
       strata-server reset-password <user>       give an account a new password
       strata-server backup                      back up the database and all files
       strata-server backups                     list the backups
       strata-server verify <backup>             check a backup
       strata-server restore <backup> [--replace]
                                                 bring back a backup; only into an empty
                                                 installation unless told to replace it
       strata-server export                      write everything into a ZIP file that can
                                                 be read without Strata, next to the backups
A backup is given by its name, as its path, or as `latest`.";

/// What the commands for backups work on. The database stays as it is: it
/// may be older than this program, or not there yet.
async fn installation() -> anyhow::Result<(AppState, Backups)> {
    let pool = strata_db::open(&database_url()?, SCHEMA)
        .await
        .context("cannot open the database")?;
    let state = AppState::with_storage(pool, storage(), operator_key()?);
    Ok((state, backups()?))
}

async fn make_backup() -> anyhow::Result<()> {
    let (state, backups) = installation().await?;
    let backup = backup::create(&state, &backups, false).await?;
    let manifest = &backup.manifest;
    println!(
        "{}: {} documents, {} files with {:.1} MB",
        backup.path.display(),
        manifest.documents,
        manifest.blobs,
        manifest.bytes as f64 / 1e6
    );
    println!("The operator key is not part of it. Keep a copy of the key somewhere else.");
    anyhow::ensure!(
        manifest.problems.is_empty(),
        "the backup was made, but it is not complete:\n{}",
        manifest.problems.join("\n")
    );
    Ok(())
}

async fn export_everything() -> anyhow::Result<()> {
    let (state, backups) = installation().await?;
    let (path, summary) = export::complete(&state, &backups.dir).await?;
    println!("{}: {} documents", path.display(), summary.documents);
    println!("Whoever has this file can read every document in it.");
    anyhow::ensure!(
        summary.problems.is_empty(),
        "the export was made, but it is not complete:\n{}",
        summary.problems.join("\n")
    );
    Ok(())
}

async fn list_backups() -> anyhow::Result<()> {
    let backups = backup::list(&backups()?.dir).await?;
    if backups.is_empty() {
        println!("There are no backups.");
    }
    for backup in backups {
        let manifest = &backup.manifest;
        println!(
            "{}  Strata {}  {} documents{}{}",
            backup.name(),
            manifest.strata_version,
            manifest.documents,
            if manifest.scheduled {
                "  by schedule"
            } else {
                ""
            },
            match manifest.problems.len() {
                0 => String::new(),
                n => format!("  INCOMPLETE: {n} problems"),
            }
        );
    }
    Ok(())
}

async fn verify_backup(name: &str) -> anyhow::Result<()> {
    let backup = backup::find(&backups()?.dir, name).await?;
    let mut problems = backup.verify().await?;
    problems.extend(backup.manifest.problems.iter().cloned());
    anyhow::ensure!(
        problems.is_empty(),
        "{} is not in order:\n{}",
        backup.name(),
        problems.join("\n")
    );
    println!(
        "{} is in order: {} documents, {} files",
        backup.name(),
        backup.manifest.documents,
        backup.manifest.blobs
    );
    Ok(())
}

async fn restore_backup(name: &str, replace: bool) -> anyhow::Result<()> {
    let (state, backups) = installation().await?;
    let backup = backup::find(&backups.dir, name).await?;
    let restored = backup::restore(&state, &backups, &backup, replace).await?;
    println!(
        "{} is back: {} documents, {} files. Everybody has to sign in again.",
        backup.name(),
        restored.documents,
        restored.files
    );
    for problem in &backup.manifest.problems {
        println!("Was not in the backup: {problem}");
    }
    Ok(())
}

fn database_url() -> anyhow::Result<String> {
    std::env::var("DATABASE_URL")
        .context("DATABASE_URL must be set, e.g. postgres://strata:password@localhost/strata")
}

async fn connect() -> anyhow::Result<sqlx::PgPool> {
    strata_db::connect(&database_url()?, SCHEMA, &MIGRATOR)
        .await
        .context("cannot open the database")
}

/// An environment variable; set but empty counts as not set, because that is
/// what compose files make of optional settings.
fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Single sign-on, if an issuer is configured.
fn sso_config() -> anyhow::Result<Option<SsoConfig>> {
    let Some(issuer) = setting("STRATA_SSO_ISSUER") else {
        return Ok(None);
    };
    Ok(Some(SsoConfig {
        issuer,
        client_id: setting("STRATA_SSO_CLIENT_ID")
            .context("STRATA_SSO_ISSUER needs STRATA_SSO_CLIENT_ID")?,
        client_secret: setting("STRATA_SSO_CLIENT_SECRET")
            .context("STRATA_SSO_ISSUER needs STRATA_SSO_CLIENT_SECRET")?,
        scopes: setting("STRATA_SSO_SCOPES")
            .unwrap_or_else(|| "profile email".into())
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        groups_claim: setting("STRATA_SSO_GROUPS_CLAIM").unwrap_or_else(|| "groups".into()),
        create_accounts: match setting("STRATA_SSO_CREATE_ACCOUNTS").as_deref() {
            None | Some("true") => true,
            Some("false") => false,
            Some(_) => anyhow::bail!("STRATA_SSO_CREATE_ACCOUNTS must be true or false"),
        },
    }))
}

/// Sending e-mails, if a mail server is configured.
fn mail_config() -> anyhow::Result<Option<MailConfig>> {
    let Some(host) = setting("STRATA_SMTP_HOST") else {
        return Ok(None);
    };
    let encryption = match setting("STRATA_SMTP_ENCRYPTION").as_deref() {
        None | Some("starttls") => MailEncryption::StartTls,
        Some("tls") => MailEncryption::Tls,
        Some("none") => MailEncryption::None,
        Some(_) => anyhow::bail!("STRATA_SMTP_ENCRYPTION must be starttls, tls, or none"),
    };
    let port = match (setting("STRATA_SMTP_PORT"), encryption) {
        (Some(port), _) => port.parse().context("STRATA_SMTP_PORT must be a port")?,
        (None, MailEncryption::StartTls) => 587,
        (None, MailEncryption::Tls) => 465,
        (None, MailEncryption::None) => 25,
    };
    let (user, password) = (setting("STRATA_SMTP_USER"), setting("STRATA_SMTP_PASSWORD"));
    anyhow::ensure!(
        user.is_some() == password.is_some(),
        "STRATA_SMTP_USER and STRATA_SMTP_PASSWORD belong together"
    );
    Ok(Some(MailConfig {
        host,
        port,
        encryption,
        user,
        password,
        from: setting("STRATA_MAIL_FROM").context("STRATA_SMTP_HOST needs STRATA_MAIL_FROM")?,
        language: match setting("STRATA_MAIL_LANGUAGE").as_deref() {
            None | Some("en") => MailLanguage::English,
            Some("de") => MailLanguage::German,
            Some(_) => anyhow::bail!("STRATA_MAIL_LANGUAGE must be en or de"),
        },
    }))
}

/// The operator-owned encryption key (STORE-04). There is no default:
/// content encrypted with a key nobody kept would be lost.
fn operator_key() -> anyhow::Result<OperatorKey> {
    std::env::var("STRATA_OPERATOR_KEY")
        .ok()
        .and_then(|hex| OperatorKey::from_hex(&hex))
        .context(
            "STRATA_OPERATOR_KEY must be set to 64 hex characters; \
             create one with `openssl rand -hex 32` and keep a copy in a safe place",
        )
}

fn storage() -> Vec<StorageBackend> {
    let root = std::env::var("STRATA_STORAGE_ROOT").unwrap_or_else(|_| "./data/blobs".into());
    tracing::debug!(%root, "attaching local-fs storage backend");
    vec![StorageBackend {
        name: "local".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(LocalFsProvider::new(root)),
    }]
}

fn backups() -> anyhow::Result<Backups> {
    let schedule = match setting("STRATA_BACKUP_AT") {
        None => None,
        Some(at) => {
            let time_zone = setting("STRATA_TIME_ZONE").unwrap_or_else(|| "UTC".into());
            let keep = match setting("STRATA_BACKUP_KEEP") {
                None => 14,
                Some(number) => number
                    .parse()
                    .context("STRATA_BACKUP_KEEP must be a number")?,
            };
            let schedule = Schedule::new(&at, &time_zone, keep)
                .context("STRATA_BACKUP_AT, STRATA_TIME_ZONE, or STRATA_BACKUP_KEEP is wrong")?;
            Some(schedule)
        }
    };
    Ok(Backups {
        dir: setting("STRATA_BACKUP_DIR")
            .unwrap_or_else(|| "./data/backups".into())
            .into(),
        database_url: database_url()?,
        schedule,
    })
}

async fn serve() -> anyhow::Result<()> {
    let operator_key = operator_key()?;
    let pool = connect().await?;

    let max_upload_bytes = match std::env::var("STRATA_MAX_UPLOAD_MB") {
        Ok(megabytes) => megabytes
            .parse::<u64>()
            .ok()
            .and_then(|mb| mb.checked_mul(1024 * 1024))
            .context("STRATA_MAX_UPLOAD_MB must be a whole number of megabytes")?,
        Err(_) => DEFAULT_MAX_UPLOAD_BYTES,
    };

    let public_url = setting("STRATA_PUBLIC_URL").unwrap_or_else(|| DEFAULT_PUBLIC_URL.into());
    let mut state = AppState::with_storage(pool, storage(), operator_key)
        .backups(backups()?)
        .max_upload_bytes(max_upload_bytes)
        .public_url(&public_url);
    let setup_code = setting("STRATA_SETUP_CODE");
    let chosen_code = setup_code.is_some();
    if let Some(code) = setup_code {
        // Whoever knows it first owns the installation, so it must not be
        // possible to guess it.
        anyhow::ensure!(
            code.len() >= 16,
            "STRATA_SETUP_CODE needs at least 16 characters; \
             create one with `openssl rand -hex 16`, or leave it out"
        );
        state = state.setup_code(&code);
    }
    if let Some(sso) = sso_config()? {
        tracing::info!(issuer = sso.issuer, "offering single sign-on");
        state = state.sso(sso);
    }
    if let Some(mail) = mail_config()? {
        tracing::info!(host = mail.host, "sending notifications by e-mail");
        state = state.mail(mail).map_err(anyhow::Error::msg)?;
    }
    let languages = setting("STRATA_OCR_LANGUAGES").unwrap_or_else(|| "deu+eng".into());
    if languages != "none" {
        match Tesseract::find(&languages).await {
            Ok(tesseract) => state = state.recognizer(Arc::new(tesseract)),
            Err(reason) => tracing::warn!(reason, "no text recognition in scans"),
        }
    }
    anyhow::ensure!(
        state.operator_key_matches().await?,
        "STRATA_OPERATOR_KEY differs from the key this installation was set up with; \
         existing encrypted content cannot be read with it"
    );

    let workflow_token = setting("STRATA_WORKFLOW_TOKEN");
    anyhow::ensure!(
        workflow_token
            .as_ref()
            .is_none_or(|token| token.len() >= 32),
        "STRATA_WORKFLOW_TOKEN needs at least 32 characters; \
         create one with `openssl rand -hex 32`"
    );
    state.set_workflow_token(workflow_token.as_deref()).await?;

    if let Some(code) = state.pending_setup_code().await? {
        match chosen_code {
            true => tracing::warn!("Strata is not set up yet. The setup code is STRATA_SETUP_CODE"),
            false => tracing::warn!("Strata is not set up yet. Setup code: {code}"),
        }
    }

    let state = Arc::new(state);
    tokio::spawn(strata_server::extract_texts(state.clone()));
    tokio::spawn(strata_server::recognize_texts(state.clone()));
    tokio::spawn(strata_server::send_mails(state.clone()));
    tokio::spawn(backup::make_backups(state.clone()));
    tokio::spawn(strata_server::check_deadlines(state.clone()));
    let app = app(state);

    let addr = std::env::var("STRATA_SERVER_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "{SERVICE} listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(strata_db::shutdown_requested())
        .await?;
    Ok(())
}
