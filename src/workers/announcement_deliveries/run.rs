use super::setup::{AnnouncementDeliveryHandler, AnnouncementDeliveryQueue};
use crate::email_client::EmailClient;
use crate::jobs::{RetryPolicy, Worker, WorkerConfig, WorkerConfigError};
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const CONCURRENCY_LIMIT: usize = 10;
const RECOVERY_BATCH_SIZE: usize = 100;
const MAX_ATTEMPTS: u8 = 8;

const EXECUTION_TIMEOUT: Duration = Duration::from_secs(30);
const LEASE_DURATION: Duration = Duration::from_secs(3 * 30); // 3 times EXECUTION_TIMEOUT

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_POLL_INTERVAL: Duration = Duration::from_secs(60);
const RECOVERY_INTERVAL: Duration = Duration::from_secs(60);

const CLAIM_ERROR_DELAY: Duration = Duration::from_secs(2);

const RETRY_POLICY_INITIAL_DELAY: Duration = Duration::from_secs(10);
const RETRY_POLICY_MAXIMUM_DELAY: Duration = Duration::from_secs(10 * 60);

pub async fn run(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    cancellation_token: CancellationToken,
) -> Result<(), WorkerConfigError> {
    run_inner(pg_pool, email_client, cancellation_token, None).await
}

pub(super) async fn run_with_heartbeat(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    cancellation_token: CancellationToken,
    heartbeat: Arc<dyn Fn() + Send + Sync>,
) -> Result<(), WorkerConfigError> {
    run_inner(pg_pool, email_client, cancellation_token, Some(heartbeat)).await
}

async fn run_inner(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    cancellation_token: CancellationToken,
    heartbeat: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Result<(), WorkerConfigError> {
    let required = u32::try_from(CONCURRENCY_LIMIT)
        .unwrap_or(u32::MAX)
        .saturating_add(2);
    let actual = pg_pool.options().get_max_connections();
    if actual < required {
        return Err(WorkerConfigError::PoolTooSmall { required, actual });
    }

    let queue = Arc::new(AnnouncementDeliveryQueue::new(pg_pool.clone()));
    let handler = Arc::new(AnnouncementDeliveryHandler::new(
        pg_pool.clone(),
        email_client,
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
            RetryPolicy::new(RETRY_POLICY_INITIAL_DELAY, RETRY_POLICY_MAXIMUM_DELAY),
        )
        .with_heartbeat(heartbeat),
    )?;
    worker.run(cancellation_token).await;

    Ok(())
}
