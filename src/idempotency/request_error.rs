use super::idempotency_error::IdempotencyError;
use super::idempotency_key::IdempotencyKeyError;
use std::time::Duration;
use thiserror::Error;

/// Outcomes callers must react to differently. Infrastructure detail stays
/// inside the opaque `Internal` variant.
#[derive(Debug, Error)]
pub(crate) enum IdempotencyRequestError {
    #[error("invalid idempotency key")]
    InvalidKey(#[source] IdempotencyKeyError),

    #[error("idempotency key was already used with different request data")]
    RequestConflict,

    #[error("idempotent operation is currently in progress")]
    InProgress,

    #[error(transparent)]
    Internal(#[from] InternalIdempotencyError),
}

impl IdempotencyRequestError {
    /// Suggested client back-off while the same key is still executing.
    pub(crate) const IN_PROGRESS_RETRY_AFTER: Duration = Duration::from_secs(5);

    /// The only way to build `Internal`; restricted to the idempotency module.
    pub(super) fn internal(source: impl Into<IdempotencyError>) -> Self {
        Self::Internal(InternalIdempotencyError(source.into()))
    }
}

/// Opaque: loggable (full source chain), but not matchable outside this module.
#[derive(Debug, Error)]
#[error("internal idempotency failure")]
pub(crate) struct InternalIdempotencyError(#[source] IdempotencyError);
