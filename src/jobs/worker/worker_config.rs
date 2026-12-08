use super::retry_policy::RetryPolicy;
use std::{sync::Arc, time::Duration};

pub(crate) type HeartbeatFn = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct WorkerConfig {
    concurrency_limit: usize,
    recovery_batch_size: usize,
    max_attempts: u8,

    lease_duration: Duration,
    execution_timeout: Duration,

    poll_interval: Duration,
    max_poll_interval: Duration,
    recovery_interval: Duration,

    claim_error_delay: Duration,
    retry_policy: RetryPolicy,

    heartbeat: Option<HeartbeatFn>,
}

impl WorkerConfig {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        concurrency_limit: usize,
        recovery_batch_size: usize,
        max_attempts: u8,
        lease_duration: Duration,
        execution_timeout: Duration,
        poll_interval: Duration,
        max_poll_interval: Duration,
        recovery_interval: Duration,
        claim_error_delay: Duration,
        retry_policy: RetryPolicy,
    ) -> Self {
        Self {
            concurrency_limit,
            recovery_batch_size,
            max_attempts,
            lease_duration,
            execution_timeout,
            poll_interval,
            max_poll_interval,
            recovery_interval,
            claim_error_delay,
            retry_policy,
            heartbeat: None,
        }
    }

    pub(crate) fn with_heartbeat(mut self, heartbeat: Option<HeartbeatFn>) -> Self {
        self.heartbeat = heartbeat;
        self
    }
}

impl WorkerConfig {
    pub(super) fn concurrency_limit(&self) -> usize {
        self.concurrency_limit
    }

    pub(super) fn recovery_batch_size(&self) -> usize {
        self.recovery_batch_size
    }

    pub(super) fn max_attempts(&self) -> u8 {
        self.max_attempts
    }

    pub(super) fn lease_duration(&self) -> Duration {
        self.lease_duration
    }

    pub(super) fn execution_timeout(&self) -> Duration {
        self.execution_timeout
    }

    pub(super) fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    pub(super) fn max_poll_interval(&self) -> Duration {
        self.max_poll_interval
    }

    pub(super) fn recovery_interval(&self) -> Duration {
        self.recovery_interval
    }

    pub(super) fn claim_error_delay(&self) -> Duration {
        self.claim_error_delay
    }

    pub(super) fn retry_policy(&self) -> &RetryPolicy {
        &self.retry_policy
    }

    pub(super) fn beat(&self) {
        if let Some(hb) = &self.heartbeat {
            hb();
        }
    }
}
