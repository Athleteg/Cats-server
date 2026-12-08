use super::saved_response::SavedResponseError;
use thiserror::Error;

#[derive(Debug, Error)]
pub(super) enum IdempotencyError {
    #[error(transparent)]
    SavedResponse(#[from] SavedResponseError),

    #[error(transparent)]
    Database(#[from] DatabaseError),
}

#[derive(Debug, Error)]
pub(super) enum DatabaseError {
    #[error("failed to begin idempotency transaction")]
    BeginTransaction(#[source] sqlx::Error),

    #[error("failed to acquire idempotency advisory lock")]
    AcquireAdvisoryLock(#[source] sqlx::Error),

    #[error("failed to load idempotency record")]
    LoadRecord(#[source] sqlx::Error),

    #[error("failed to save idempotency response")]
    SaveResponse(#[source] sqlx::Error),

    #[error("failed to commit idempotent operation")]
    Commit(#[source] sqlx::Error),
}
