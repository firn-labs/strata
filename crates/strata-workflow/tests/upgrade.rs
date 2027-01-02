//! An installation of version 0.5 becomes one of this version without losing
//! anything (OPS-03). Here rather than with the server, because both services
//! are part of it.

use serde_json::Value;
use sqlx::PgPool;

/// What 0.5 kept that is still kept in the same place.
const TABLES: [&str; 17] = [
    "strata_server.audit_log",
    "strata_server.blobs",
    "strata_server.deletions",
    "strata_server.document_texts",
    "strata_server.document_types",
    "strata_server.document_versions",
    "strata_server.documents",
    "strata_server.dossier_entries",
    "strata_server.dossiers",
    "strata_server.folders",
    "strata_server.group_members",
    "strata_server.groups",
    "strata_server.retention_notifications",
    "strata_server.settings",
    "strata_server.users",
    "strata_server.document_search",
    "strata_workflow.runs",
];

async fn rows(pool: &PgPool, table: &str) -> Vec<Value> {
    let query = format!("SELECT to_jsonb(t) FROM {table} t ORDER BY to_jsonb(t)::text");
    sqlx::query_scalar(sqlx::AssertSqlSafe(query))
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Whether `new` has everything `old` had; columns may have been added.
fn kept(old: &Value, new: &Value) -> bool {
    let (old, new) = (old.as_object().unwrap(), new.as_object().unwrap());
    old.iter().all(|(column, value)| {
        // Runs are stored in columns now instead of as a whole.
        column == "record" || new.get(column) == Some(value)
    })
}

#[sqlx::test(migrations = false)]
async fn nothing_of_0_5_gets_lost(pool: PgPool) {
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut url = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    url.set_path(&name);
    let url = url.as_str();

    // What pg_dump writes changes settings, so it gets a connection of its own.
    let loader = PgPool::connect(url).await.unwrap();
    sqlx::raw_sql(include_str!("fixtures/0.5.sql"))
        .execute(&loader)
        .await
        .unwrap();
    loader.close().await;

    let mut before = Vec::new();
    for table in TABLES {
        before.push(rows(&pool, table).await);
    }
    let flows = rows(&pool, "strata_workflow.flows").await;
    let events = rows(&pool, "strata_server.status_events").await;
    assert!(before[6].len() > 5 && flows.len() == 1 && !events.is_empty());

    strata_db::connect(url, strata_server::SCHEMA, &strata_server::MIGRATOR)
        .await
        .unwrap();
    strata_db::connect(url, strata_workflow::SCHEMA, &strata_workflow::MIGRATOR)
        .await
        .unwrap();

    for (table, old) in TABLES.iter().zip(before) {
        let new = rows(&pool, table).await;
        for row in &old {
            assert!(
                new.iter().any(|candidate| kept(row, candidate)),
                "lost from {table}: {row}"
            );
        }
        // Only accounts of services are added.
        if !table.ends_with(".users") {
            assert_eq!(new.len(), old.len(), "{table}");
        }
    }
    let versions = rows(&pool, "strata_workflow.flow_versions").await;
    assert_eq!(versions[0]["definition"], flows[0]["definition"]);
    // Flows did nothing in 0.5, and must not start to by themselves.
    let flows = rows(&pool, "strata_workflow.flows").await;
    assert_eq!(flows[0]["enabled"], false);
    assert_eq!(
        rows(&pool, "strata_server.document_events").await.len(),
        events.len()
    );
}
