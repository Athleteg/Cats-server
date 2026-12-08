use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum ConfirmationQueueError {
    #[error("queue numeric configuration is out of range")]
    NumericOutOfRange,

    #[error(transparent)]
    Database(#[from] sqlx::Error),
}
