use super::super::{
    durable_queue::DurableQueue,
    handler::{ClaimedJob, HandleResult, JobFailureKind, JobHandler},
};
use super::{worker_config::WorkerConfig, worker_config_error::WorkerConfigError};
use crate::jobs::handler::JobHandlerError;
use futures::StreamExt;
use std::{sync::Arc, time::Duration};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

// Defensive configuration ceiling, not a throughput target.
// Keep `DATABASE_WORKER_MAX_CONNECTIONS` >= concurrency + 2
// (claim/recovery loop + retention cleanup).
const MAX_CONCURRENCY_LIMIT: usize = 255;

pub(crate) struct Worker<Q, H> {
    queue: Arc<Q>,
    handler: Arc<H>,
    config: WorkerConfig,
}

impl<Q, H> Worker<Q, H>
where
    Q: DurableQueue,
    H: JobHandler<Q::Job, Success = Q::Success>,
{
    pub(crate) fn new(
        queue: Arc<Q>,
        handler: Arc<H>,
        config: WorkerConfig,
    ) -> Result<Self, WorkerConfigError> {
        if config.concurrency_limit() == 0 || config.concurrency_limit() > MAX_CONCURRENCY_LIMIT {
            return Err(WorkerConfigError::InvalidConcurrency);
        }

        if config.recovery_batch_size() == 0 {
            return Err(WorkerConfigError::InvalidRecoveryBatchSize);
        }

        if config.max_attempts() == 0 {
            return Err(WorkerConfigError::InvalidMaxAttempts);
        }

        if config.lease_duration().is_zero()
            || config.execution_timeout().is_zero()
            || config.poll_interval().is_zero()
            || config.max_poll_interval().is_zero()
            || config.recovery_interval().is_zero()
            || config.claim_error_delay().is_zero()
            || config.retry_policy().initial_delay().is_zero()
            || config.retry_policy().maximum_delay().is_zero()
        {
            return Err(WorkerConfigError::InvalidDuration);
        }

        if config.max_poll_interval() < config.poll_interval() {
            return Err(WorkerConfigError::InvalidPollInterval);
        }

        if config.lease_duration() <= config.execution_timeout() {
            return Err(WorkerConfigError::LeaseTooShort);
        }

        if config.retry_policy().maximum_delay() < config.retry_policy().initial_delay() {
            return Err(WorkerConfigError::InvalidRetryPolicy);
        }

        Ok(Self {
            queue,
            handler,
            config,
        })
    }
}

impl<Q, H> Worker<Q, H>
where
    Q: DurableQueue,
    H: JobHandler<Q::Job, Success = Q::Success>,
{
    // 0.5s → 1s → 2s → 4s → 8s → 16s → 32s → 60s
    pub(crate) async fn run(&self, cancellation_token: CancellationToken) {
        let mut next_recovery = Instant::now();
        let mut idle_poll_interval = self.config.poll_interval();
        let mut jitter_state = new_jitter_seed();

        loop {
            if cancellation_token.is_cancelled() {
                return; // shutdown all futures and return.
            }

            self.config.beat();

            if Instant::now() >= next_recovery {
                next_recovery = if self.recover_expired().await {
                    // A full batch means more expired leases may remain.
                    Instant::now()
                } else {
                    Instant::now() + self.config.recovery_interval()
                };

                // Cancellation may have arrived while recovery was running.
                if cancellation_token.is_cancelled() {
                    return;
                }
            }

            match self.claim_and_process().await {
                Ok(0) => {
                    let jittered_poll = jittered_duration(idle_poll_interval, &mut jitter_state);

                    // Never let idle polling postpone lease recovery.
                    let until_recovery = next_recovery.saturating_duration_since(Instant::now());

                    sleep_or_cancel(jittered_poll.min(until_recovery), &cancellation_token).await;

                    idle_poll_interval =
                        next_poll_interval(idle_poll_interval, self.config.max_poll_interval());
                }
                Ok(_) => {
                    // Continue immediately while work is available.
                    idle_poll_interval = self.config.poll_interval();
                }
                Err(error) => {
                    tracing::error!(
                        error = ?error,
                        "queue claim failed"
                    );

                    idle_poll_interval = self.config.poll_interval();

                    let retry_delay =
                        jittered_duration(self.config.claim_error_delay(), &mut jitter_state);
                    let until_recovery = next_recovery.saturating_duration_since(Instant::now());

                    sleep_or_cancel(retry_delay.min(until_recovery), &cancellation_token).await;
                }
            }
        }
    }

    /// Returns true when a full recovery batch was processed and more expired leases may remain.
    async fn recover_expired(&self) -> bool {
        match self
            .queue
            .recover_expired(
                self.config.recovery_batch_size(),
                self.config.max_attempts(),
            )
            .await
        {
            Ok(0) => false,
            Ok(recovered) => {
                tracing::warn!(recovered, "expired job leases recovered");

                let batch_size =
                    u64::try_from(self.config.recovery_batch_size()).unwrap_or(u64::MAX);

                // Recovery can update at most `batch_size` rows. Reaching the
                // limit does not prove that more exist, but it means the query may
                // have been capped, so perform another bounded pass next loop.
                recovered >= batch_size
            }
            Err(err) => {
                tracing::error!(error = ?err, "expired job lease recovery failed");
                false
            }
        }
    }

    async fn claim_and_process(&self) -> Result<usize, Q::Error> {
        // Claim only jobs that can start immediately.
        // Claiming a larger batch risks leases expiring while jobs wait in app memory.
        let claimed_jobs = self
            .queue
            .claim(
                self.config.concurrency_limit(),
                self.config.lease_duration(),
                self.config.max_attempts(),
            )
            .await?;

        let total_count = claimed_jobs.len();

        futures::stream::iter(claimed_jobs)
            .for_each_concurrent(self.config.concurrency_limit(), |job| self.process(job))
            .await;

        Ok(total_count)
    }

    async fn process(&self, claimed_job: ClaimedJob<Q::Job>) {
        let execution_unit = tokio::time::timeout(
            self.config.execution_timeout(),
            self.handler.handle(&claimed_job),
        )
        .await;

        let settlement = match execution_unit {
            Ok(Ok(HandleResult::Succeeded(success))) => {
                self.queue.mark_succeeded(&claimed_job, &success).await
            }

            Ok(Ok(HandleResult::Skipped(reason))) => {
                self.queue
                    .mark_skipped(&claimed_job, &bounded_error(&reason.to_string()))
                    .await
            }

            Ok(Ok(HandleResult::Abandoned)) => {
                tracing::warn!(
                    job = ?claimed_job,
                    attempt = claimed_job.attempt(),
                    "job handler discovered a lost lease"
                );
                return;
            }

            Ok(Err(err)) => {
                let err_msg = bounded_error(err.safe_message());

                tracing::warn!(
                    job = ?claimed_job,
                    attempt = claimed_job.attempt(),
                    error = ?err,
                    kind = ?err.kind(),
                    "job handler failed"
                );

                if matches!(err.kind(), JobFailureKind::Permanent)
                    || claimed_job.attempt() >= self.config.max_attempts()
                {
                    self.queue.mark_dead(&claimed_job, &err_msg).await
                } else {
                    let delay = self
                        .config
                        .retry_policy()
                        .delay(claimed_job.attempt(), claimed_job.jitter_seed());
                    self.queue.reschedule(&claimed_job, delay, &err_msg).await
                }
            }

            Err(_) => {
                const TIMEOUT_MSG: &str = "job execution timed out";

                if claimed_job.attempt() >= self.config.max_attempts() {
                    self.queue.mark_dead(&claimed_job, TIMEOUT_MSG).await
                } else {
                    let delay = self
                        .config
                        .retry_policy()
                        .delay(claimed_job.attempt(), claimed_job.jitter_seed());
                    self.queue
                        .reschedule(&claimed_job, delay, TIMEOUT_MSG)
                        .await
                }
            }
        };

        match settlement {
            Ok(true) => {}
            Ok(false) => {
                tracing::warn!(
                    job = ?claimed_job,
                    attempt = claimed_job.attempt(),
                    "job settlement rejected because lease was lost"
                );
            }
            Err(error) => {
                tracing::error!(
                    job = ?claimed_job,
                    attempt = claimed_job.attempt(),
                    error = ?error,
                    "job settlement failed"
                );
            }
        }
    }
}

// HELPERS:
const MAX_STORED_ERROR_BYTES_SIZE: usize = 4096;
const MINIMUM_POLL_JITTER_PERCENT: u64 = 80;
// The remainder produces 0 through 20, resulting in an inclusive
// jitter range of 80% through 100%.
const POLL_JITTER_BUCKET_COUNT: u64 = 21;

fn bounded_error(val: &str) -> String {
    if val.len() <= MAX_STORED_ERROR_BYTES_SIZE {
        return val.to_string();
    }

    let mut end = MAX_STORED_ERROR_BYTES_SIZE;

    // Characters can occupy multiple bytes. Slicing in the middle of one would panic.
    while !val.is_char_boundary(end) {
        end -= 1
    }

    val[..end].to_string()
}

async fn sleep_or_cancel(duration: Duration, cancellation_token: &CancellationToken) {
    tokio::select! {
        _ = tokio::time::sleep(duration) => {}
        _ = cancellation_token.cancelled() => {}
    }
}

fn next_poll_interval(current: Duration, maximum: Duration) -> Duration {
    current.checked_mul(2).unwrap_or(maximum).min(maximum)
}

fn new_jitter_seed() -> u64 {
    let id = uuid::Uuid::new_v4();

    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&id.as_bytes()[..8]);

    // XOR shift requires a non-zero state. Setting the low bit
    // guarantees that requirement without a magic fallback value.
    u64::from_le_bytes(bytes) | 1
}

/// Applies downward-only 80–100% scheduling jitter.
///
/// For example, a 60-second interval becomes 48–60 seconds.
/// Jitter desynchronizes worker replicas without exceeding the
/// configured maximum poll interval.
fn jittered_duration(duration: Duration, state: &mut u64) -> Duration {
    // XOR shift 64's established (13, 7, 17) shift tuple advances a
    // non-zero 64-bit state. This is scheduling jitter, not security
    // or cryptographic randomness.
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;

    let percent = (MINIMUM_POLL_JITTER_PERCENT + (*state % POLL_JITTER_BUCKET_COUNT)) as f64;

    duration.mul_f64(percent / 100.0)
}
