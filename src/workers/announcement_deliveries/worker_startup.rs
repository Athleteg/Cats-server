use super::super::signal_handling::shutdown_signal;
use super::run;
use crate::{common, email_client::EmailClient, jobs::WorkerConfigError};
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

// Must be shorter than the process manager's termination grace period.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(55);

pub async fn run_worker_process(
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
) -> Result<(), WorkerConfigError> {
    let cancellation_token = CancellationToken::new();
    let heartbeat = Arc::new(|| common::liveness::beat("announcement_worker"));
    let worker =
        run::run_with_heartbeat(pg_pool, email_client, cancellation_token.clone(), heartbeat);

    tokio::pin!(worker);

    tokio::select! {
        res = &mut worker => res,

        _ = shutdown_signal() => {
            tracing::info!(
                shutdown_grace_seconds = SHUTDOWN_GRACE.as_secs(),
                "shutdown signal received; stopping announcement worker"
            );

            // Requests that the worker stop claiming new batches after the
            // currently running queue operation or batch completes.
            cancellation_token.cancel();

            // Wait for in-flight handlers and settlement, but do not wait
            // indefinitely for blocked claim/recovery/settlement queries.
            match tokio::time::timeout(SHUTDOWN_GRACE, &mut worker).await {
                Ok(res) => res,

                Err(_) => {
                    tracing::warn!(
                        shutdown_grace_seconds = SHUTDOWN_GRACE.as_secs(),
                        "announcement worker shutdown grace period expired; \
                         unfinished leases will be recovered after expiration"
                    );

                    Ok(())
                }
            }
        }
    }
}
