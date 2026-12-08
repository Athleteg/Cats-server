//! Postgres connection pools for the API process and the worker process.
//!
//! Each OS process creates exactly ONE pool:
//!   - API process    -> `create_db_pool_and_connect`
//!   - Worker process -> `create_worker_db_pool_and_connect`
//!
//! # Connection budget
//! Pools in different processes know nothing about each other. Postgres only
//! sees the total, which must fit within the server limit:
//!
//! ```text
//! api_max * api_replicas
//! + worker_max * worker_replicas
//! + headroom (migrations, psql, monitoring, backups)
//! <= max_connections - superuser_reserved_connections - reserved_connections
//! ```
//!
//! Count replicas at their PEAK. During a rolling deploy, old and new pods
//! run at the same time. Use `check_connection_budget` at startup to catch
//! a mis-sized deployment early.

use super::pool_kind::{PoolKind, PoolProfile};
use crate::config;
use sqlx::{
    PgPool,
    postgres::{PgConnection, PgPoolOptions},
};
use std::time::Duration;

/// API process pool. Size: `DATABASE_API_MAX_CONNECTIONS`.
pub async fn create_db_pool_and_connect(
    database_config: &config::DatabaseSettings,
) -> Result<PgPool, sqlx::Error> {
    let max_connections = database_config.pool_settings().api_max_connections();
    create_pool(database_config, max_connections, PoolKind::Api).await
}

pub async fn create_worker_db_pool_and_connect(
    database_config: &config::DatabaseSettings,
) -> Result<PgPool, sqlx::Error> {
    let max_connections = database_config.pool_settings().worker_max_connections();
    create_pool(database_config, max_connections, PoolKind::Worker).await
}

/// Tasks run sequentially: one connection in use, one spare.
/// Covered by DATABASE_CONNECTION_HEADROOM (document it in the .env files).
const MAINTENANCE_MAX_CONNECTIONS: u32 = 2;

pub async fn create_maintenance_db_pool_and_connect(
    database_config: &config::DatabaseSettings,
) -> Result<PgPool, sqlx::Error> {
    create_pool(
        database_config,
        MAINTENANCE_MAX_CONNECTIONS,
        PoolKind::Maintenance,
    )
    .await
}

async fn create_pool(
    database_config: &config::DatabaseSettings,
    max_connections: u32,
    kind: PoolKind,
) -> Result<PgPool, sqlx::Error> {
    if max_connections == 0 {
        return Err(sqlx::Error::Configuration(
            "max_connections must be greater than 0".into(),
        ));
    }

    let profile = kind.profile();

    let connect_options = database_config
        .connect_options()
        .application_name(profile.application_name);

    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(profile.acquire_timeout)
        .idle_timeout(profile.idle_timeout)
        .max_lifetime(profile.max_lifetime)
        // Default is true. Stated explicitly because it is what saves us from
        // connections silently dropped by the network or a DB restart.
        .test_before_acquire(true)
        .after_connect(move |connection, _metadata| {
            Box::pin(async move { apply_session_limits(connection, &profile).await })
        })
        // Opens one connection immediately, so a bad config fails at startup.
        .connect_with(connect_options)
        .await
}

/// Session-level limits, applied once per physical connection, in one round trip.
///
/// NOTE: if you put PgBouncer in *transaction* pooling mode in front of
/// Postgres, session settings are not reliable. Use role-level settings instead:
///   ALTER ROLE api_user    SET statement_timeout = '30s';
///   ALTER ROLE worker_user SET statement_timeout = '15s', lock_timeout = '3s';
async fn apply_session_limits(
    connection: &mut PgConnection,
    profile: &PoolProfile,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "SELECT set_config('statement_timeout', $1, false), \
                set_config('lock_timeout', $2, false), \
                set_config('idle_in_transaction_session_timeout', $3, false)",
    )
    .bind(pg_duration(profile.statement_timeout))
    .bind(
        profile
            .lock_timeout
            .map_or_else(|| "0".to_owned(), pg_duration),
    )
    .bind(pg_duration(profile.idle_in_transaction_timeout))
    .execute(connection)
    .await?;
    Ok(())
}

fn pg_duration(d: Duration) -> String {
    format!("{}ms", d.as_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pg_duration_formats_milliseconds() {
        assert_eq!(pg_duration(Duration::from_secs(15)), "15000ms");
        assert_eq!(pg_duration(Duration::from_millis(250)), "250ms");
    }
}
