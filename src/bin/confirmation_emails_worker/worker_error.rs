use thiserror::Error;
use cats::{config, email_client, jobs};

#[derive(Debug, Error)]
pub(super) enum ConfirmationWorkerStartupError {
    #[error("failed to load worker configuration")]
    Config(#[source] config::ConfigError),

    #[error("failed to create the worker database pool")]
    Database(#[source] sqlx::Error),

    #[error("failed to construct the email client")]
    EmailClient(#[source] email_client::EmailClientError),

    #[error(transparent)]
    WorkerConfig(#[from] jobs::WorkerConfigError),
}
