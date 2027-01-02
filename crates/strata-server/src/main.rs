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
//! `strata-server reset-password <user>` gives an account a new password
//! instead, for operators who locked themselves out.

use std::sync::Arc;

use anyhow::Context;
use strata_common::BackendLocation;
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
        _ => anyhow::bail!("usage: strata-server [reset-password <user>]"),
    }
}

async fn connect() -> anyhow::Result<sqlx::PgPool> {
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL must be set, e.g. postgres://strata:password@localhost/strata")?;
    strata_db::connect(&database_url, SCHEMA, &MIGRATOR)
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

async fn serve() -> anyhow::Result<()> {
    // The operator-owned encryption key (STORE-04). There is no default:
    // content encrypted with a key nobody kept would be lost.
    let operator_key = std::env::var("STRATA_OPERATOR_KEY")
        .ok()
        .and_then(|hex| OperatorKey::from_hex(&hex))
        .context(
            "STRATA_OPERATOR_KEY must be set to 64 hex characters; \
             create one with `openssl rand -hex 32` and keep a copy in a safe place",
        )?;

    let pool = connect().await?;

    let max_upload_bytes = match std::env::var("STRATA_MAX_UPLOAD_MB") {
        Ok(megabytes) => megabytes
            .parse::<u64>()
            .ok()
            .and_then(|mb| mb.checked_mul(1024 * 1024))
            .context("STRATA_MAX_UPLOAD_MB must be a whole number of megabytes")?,
        Err(_) => DEFAULT_MAX_UPLOAD_BYTES,
    };

    let storage_root =
        std::env::var("STRATA_STORAGE_ROOT").unwrap_or_else(|_| "./data/blobs".into());
    tracing::info!(root = %storage_root, "attaching local-fs storage backend");
    let backends = vec![StorageBackend {
        name: "local".into(),
        location: BackendLocation::Internal,
        provider: Arc::new(LocalFsProvider::new(storage_root)),
    }];

    let public_url = setting("STRATA_PUBLIC_URL").unwrap_or_else(|| DEFAULT_PUBLIC_URL.into());
    let mut state = AppState::with_storage(pool, backends, operator_key)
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
    let app = app(state);

    let addr = std::env::var("STRATA_SERVER_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "{SERVICE} listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(strata_db::shutdown_requested())
        .await?;
    Ok(())
}
