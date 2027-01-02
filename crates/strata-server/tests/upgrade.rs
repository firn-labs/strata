//! Upgrades: an installation of 0.5 is taken along, and an older program
//! leaves a newer database alone (OPS-03).

use std::path::Path;

use sqlx::PgPool;
use sqlx::migrate::Migrator;
use strata_db::ConnectError;
use strata_server::{MIGRATOR, SCHEMA};

/// The address of the test's own database.
async fn url_of(pool: &PgPool) -> String {
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await
        .unwrap();
    let mut url = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    url.set_path(&name);
    url.into()
}

/// The migrations an earlier version had.
async fn migrator_up_to(version: i64) -> Migrator {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let all = Migrator::new(dir).await.unwrap();
    let earlier: Vec<_> = all
        .iter()
        .filter(|m| m.version <= version)
        .cloned()
        .collect();
    Migrator::with_migrations(earlier)
}

#[sqlx::test(migrations = false)]
async fn an_older_program_refuses_a_newer_database(pool: PgPool) {
    let url = url_of(&pool).await;
    strata_db::connect(&url, SCHEMA, &MIGRATOR).await.unwrap();
    let older = migrator_up_to(3).await;
    let refused = strata_db::connect(&url, SCHEMA, &older).await.unwrap_err();
    assert!(matches!(refused, ConnectError::Newer { known: 3, .. }));
    assert!(refused.to_string().contains("newer version of Strata"));
    // And the newer one still works.
    strata_db::connect(&url, SCHEMA, &MIGRATOR).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_failed_upgrade_says_so_and_keeps_what_was_there(pool: PgPool) {
    let url = url_of(&pool).await;
    let old = strata_db::connect(&url, SCHEMA, &migrator_up_to(3).await)
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO groups VALUES ('accounting', now());
         CREATE TABLE notifications (in_the_way INT)",
    )
    .execute(&old)
    .await
    .unwrap();
    let failed = strata_db::connect(&url, SCHEMA, &MIGRATOR)
        .await
        .unwrap_err();
    assert!(matches!(failed, ConnectError::Upgrade { .. }), "{failed:?}");
    // The step that failed left no half of itself behind.
    let (groups, email): (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM groups),
                EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_name = 'users' AND column_name = 'email')",
    )
    .fetch_one(&old)
    .await
    .unwrap();
    assert_eq!((groups, email), (1, false));
}
