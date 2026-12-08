use super::worker_error::ConfirmationWorkerStartupError;
use std::sync::Arc;
use cats::{
    config::{self, FromEnv},
    database, email_client, workers,
};

pub(super) async fn build() -> Result<(), ConfirmationWorkerStartupError> {
    // Least privilege: no session/CSRF keys. APP_BASE_URL is parsed and validated by the config.
    let config = config::ConfirmationWorkerConfig::from_env()
        .map_err(ConfirmationWorkerStartupError::Config)?;

    let pg_pool = database::create_worker_db_pool_and_connect(&config.database)
        .await
        .map_err(ConfirmationWorkerStartupError::Database)?;

    database::check_connection_budget(&pg_pool, config.database.pool_settings()).await;

    let email_client = email_client::EmailClient::try_from(config.email_client)
        .map_err(ConfirmationWorkerStartupError::EmailClient)?;

    workers::confirmation_emails::run_worker_process(
        pg_pool.clone(),
        Arc::new(email_client),
        config.base_url,
    )
    .await?;

    pg_pool.close().await;
    Ok(())
}
