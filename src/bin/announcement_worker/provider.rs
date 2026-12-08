use super::worker_error::WorkerStartupError;
use std::sync::Arc;
use cats::{
    config::{self, FromEnv},
    database, email_client, workers,
};

pub(super) async fn build() -> Result<(), WorkerStartupError> {
    // Least privilege: no session/CSRF keys, no public base URL.
    let config = config::EmailWorkerConfig::from_env().map_err(WorkerStartupError::Config)?;

    let pg_pool = database::create_worker_db_pool_and_connect(&config.database)
        .await
        .map_err(WorkerStartupError::Database)?;

    // Logs only; never blocks startup.
    database::check_connection_budget(&pg_pool, config.database.pool_settings()).await;

    let email_client = email_client::EmailClient::try_from(config.email_client)
        .map_err(WorkerStartupError::EmailClient)?;

    workers::announcement_deliveries::run_worker_process(pg_pool.clone(), Arc::new(email_client))
        .await
        .map_err(WorkerStartupError::WorkerConfig)?;

    pg_pool.close().await;
    Ok(())
}
