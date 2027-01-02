//! PostgreSQL plumbing shared by the Strata services.
//!
//! Both services may use the same database: each one lives in its own
//! schema and brings its own migrations, so neither sees the other's tables.

use std::str::FromStr;

use jiff::Timestamp;
use serde::de::DeserializeOwned;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgConnection, PgPool};

/// Why a service cannot work with its database.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// Going on could damage data this program knows nothing about.
    #[error(
        "this database was already used by a newer version of Strata \
         (its schema {schema} is at {found}, this program knows {known}). \
         Nothing was changed. Start that version or a later one; to go back, \
         restore a backup from before the upgrade, see docs/operations.md"
    )]
    Newer {
        schema: &'static str,
        found: i64,
        known: i64,
    },
    #[error(
        "upgrading the database failed; the schema {schema} is as the last successful step \
         left it. To go back, restore the backup from before the upgrade, see docs/operations.md"
    )]
    Upgrade {
        schema: &'static str,
        #[source]
        source: MigrateError,
    },
}

/// Connect to `url`, working inside `schema`, and bring it up to date.
///
/// Migrations run on every start; concurrent starts are serialized by
/// SQLx's migration lock.
pub async fn connect(
    url: &str,
    schema: &'static str,
    migrator: &Migrator,
) -> Result<PgPool, ConnectError> {
    let pool = open(url, schema).await?;
    let known = latest_migration(migrator);
    let mut conn = pool.acquire().await?;
    if let Some(found) = migration_of(&mut conn, schema)
        .await?
        .filter(|found| *found > known)
    {
        return Err(ConnectError::Newer {
            schema,
            found,
            known,
        });
    }
    drop(conn);
    // `schema` is a compile-time constant of the calling service.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE SCHEMA IF NOT EXISTS {schema}"
    )))
    .execute(&pool)
    .await?;
    migrator
        .run(&pool)
        .await
        .map_err(|source| ConnectError::Upgrade { schema, source })?;
    Ok(pool)
}

/// Connect to `url`, working inside `schema`, and leave everything as it is.
pub async fn open(url: &str, schema: &'static str) -> Result<PgPool, sqlx::Error> {
    let options = PgConnectOptions::from_str(url)?.options([("search_path", schema)]);
    PgPoolOptions::new().connect_with(options).await
}

/// The newest migration `schema` has seen; `None` if there is no such schema.
pub async fn migration_of(
    conn: &mut PgConnection,
    schema: &'static str,
) -> Result<Option<i64>, sqlx::Error> {
    let table = format!("{schema}._sqlx_migrations");
    let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
        .bind(&table)
        .fetch_one(&mut *conn)
        .await?;
    if !exists {
        return Ok(None);
    }
    // `schema` is a compile-time constant of the caller.
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT max(version) FROM {table}"
    )))
    .fetch_one(conn)
    .await
}

/// The newest migration there is.
pub fn latest_migration(migrator: &Migrator) -> i64 {
    migrator.iter().map(|m| m.version).max().unwrap_or(0)
}

/// The current time in the precision PostgreSQL stores (microseconds), so a
/// record returned right after writing equals the one read back later.
pub fn now() -> Timestamp {
    let now = Timestamp::now();
    Timestamp::from_microsecond(now.as_microsecond()).unwrap_or(now)
}

/// Whether the client sent text PostgreSQL cannot represent (a NUL
/// character) — the caller's mistake, not a server failure.
pub fn is_invalid_text(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|e| e.code())
        .is_some_and(|code| code == "22021" || code == "22P05")
}

/// Read a unit enum stored under its serde name.
pub fn parse_enum<T: DeserializeOwned>(name: String) -> Result<T, sqlx::Error> {
    serde_json::from_value(serde_json::Value::String(name))
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

/// Resolves when the process is asked to stop (Ctrl+C, or SIGTERM as sent
/// by `docker stop`), so requests in progress can finish first.
pub async fn shutdown_requested() {
    let interrupt = async { tokio::signal::ctrl_c().await.ok() };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("SIGTERM can be handled");
        tokio::select! {
            _ = interrupt => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    interrupt.await;
}
