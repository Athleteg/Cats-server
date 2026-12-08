// src/workers/confirmation_emails/run.rs
use super::setup::{ConfirmationEmailHandler, ConfirmationEmailQueue};
use crate::{
    email_client::EmailClient,
    jobs::{RetryPolicy, Worker, WorkerConfig, WorkerConfigError},
    models::application_base_url::ApplicationBaseUrl,
};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

const CONCURRENCY_LIMIT: usize = 10;
const RECOVERY_BATCH_SIZE: usize = 100;
const MAX_ATTEMPTS: u8 = 8;
const EXECUTION_TIMEOUT: Duration = Duration::from_secs(30);
const LEASE_DURATION: Duration = Duration::from_secs(90);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const MAX_POLL_INTERVAL: Duration = Duration::from_secs(15);
const RECOVERY_INTERVAL: Duration = Duration::from_secs(30);
const CLAIM_ERROR_DELAY: Duration = Duration::from_secs(2);
const RETRY_INITIAL_DELAY: Duration = Duration::from_secs(5);
const RETRY_MAX_DELAY: Duration = Duration::from_secs(5 * 60);

pub async fn run(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    base_url: ApplicationBaseUrl,
    cancellation_token: CancellationToken,
) -> Result<(), WorkerConfigError> {
    run_inner(pg_pool, email_client, base_url, cancellation_token, None).await
}

pub(super) async fn run_with_heartbeat(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    base_url: ApplicationBaseUrl,
    cancellation_token: CancellationToken,
    heartbeat: Arc<dyn Fn() + Send + Sync>,
) -> Result<(), WorkerConfigError> {
    run_inner(
        pg_pool,
        email_client,
        base_url,
        cancellation_token,
        Some(heartbeat),
    )
    .await
}

async fn run_inner(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    base_url: ApplicationBaseUrl,
    cancellation_token: CancellationToken,
    heartbeat: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Result<(), WorkerConfigError> {
    let required = (CONCURRENCY_LIMIT as u32).saturating_add(2);
    let actual = pg_pool.options().get_max_connections();
    if actual < required {
        return Err(WorkerConfigError::PoolTooSmall { required, actual });
    }

    let queue = Arc::new(ConfirmationEmailQueue::new(pg_pool.clone()));
    let handler = Arc::new(ConfirmationEmailHandler::new(
        pg_pool,
        email_client,
        base_url,
    ));

    let worker = Worker::new(
        queue,
        handler,
        WorkerConfig::new(
            CONCURRENCY_LIMIT,
            RECOVERY_BATCH_SIZE,
            MAX_ATTEMPTS,
            LEASE_DURATION,
            EXECUTION_TIMEOUT,
            POLL_INTERVAL,
            MAX_POLL_INTERVAL,
            RECOVERY_INTERVAL,
            CLAIM_ERROR_DELAY,
            RetryPolicy::new(RETRY_INITIAL_DELAY, RETRY_MAX_DELAY),
        )
        .with_heartbeat(heartbeat),
    )?;
    worker.run(cancellation_token).await;
    Ok(())
}
