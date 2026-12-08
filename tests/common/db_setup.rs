use sqlx::{Connection, Executor};
use std::{
    process,
    sync::atomic::{AtomicU64, Ordering},
    time,
};
use cats::config;

const MAINTENANCE_DB_NAME: &str = "postgres";
static NEXT_DB_ID: AtomicU64 = AtomicU64::new(1);

/// Returns the settings pointing at a fresh, migrated database, and its name.
pub(super) async fn configure_database_settings(
    settings: config::DatabaseSettings,
) -> (config::DatabaseSettings, String) {
    // Create test connect opts within super db `postgres`
    let db_name = unique_database_name();

    // Connect as `app_user` to existing database `postgres`
    let mut connection = sqlx::PgConnection::connect_with(
        &settings.connect_options_with_database_name(MAINTENANCE_DB_NAME),
    )
    .await
    .expect("Failed to connect to the maintenance database");

    // Create unique database for test
    connection
        .execute(format!(r#"CREATE DATABASE "{db_name}";"#).as_str())
        .await
        .expect("Failed to create test database");
    connection
        .close()
        .await
        .expect("Failed to close maintenance connection");

    // Create pool for tests
    let pool = sqlx::PgPool::connect_with(settings.connect_options_with_database_name(&db_name))
        .await
        .expect("Failed to connect to test database");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Failed to migrate test database");
    pool.close().await;

    (settings.with_database_name(db_name.clone()), db_name)
}

fn unique_database_name() -> String {
    let nanos = time::SystemTime::now()
        .duration_since(time::UNIX_EPOCH)
        .expect("System time is before UNIX_EPOCH")
        .as_nanos();
    let counter = NEXT_DB_ID.fetch_add(1, Ordering::Relaxed);
    format!("test_db_{}_{}_{}", process::id(), nanos, counter)
}
