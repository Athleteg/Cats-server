use thiserror::Error;
use cats::config;

#[derive(Debug, Error)]
pub(super) enum MaintenanceStartupError {
    #[error("failed to load database configuration")]
    Config(#[source] config::ConfigError),

    #[error("failed to create the maintenance database pool")]
    Database(#[source] sqlx::Error),
}
