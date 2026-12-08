use super::worker_error::MaintenanceStartupError;
use cats::{
    config::{self, FromEnv},
    database, workers,
};

pub(super) async fn build() -> Result<(), MaintenanceStartupError> {
    // Least privilege: database only.
    let config = config::DatabaseConfig::from_env().map_err(MaintenanceStartupError::Config)?;
    let pool = database::create_maintenance_db_pool_and_connect(&config.database)
        .await
        .map_err(MaintenanceStartupError::Database)?;

    workers::maintenance::run_maintenance_process(pool.clone()).await;
    pool.close().await;
    Ok(())
}
