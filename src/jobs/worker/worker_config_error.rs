use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkerConfigError {
    #[error("worker concurrency must be between 1 and 255")]
    InvalidConcurrency,

    #[error("recovery batch size must be positive")]
    InvalidRecoveryBatchSize,

    #[error("maximum attempts must be positive")]
    InvalidMaxAttempts,

    #[error("worker duration must be positive")]
    InvalidDuration,

    #[error("maximum poll interval must not be shorter than the initial poll interval")]
    InvalidPollInterval,

    #[error("lease duration must exceed execution timeout")]
    LeaseTooShort,

    #[error("maximum retry delay must not be less than initial retry delay")]
    InvalidRetryPolicy,

    #[error("worker pool has {actual} connections; needs at least {required} (concurrency + 2)")]
    PoolTooSmall { required: u32, actual: u32 },
}
