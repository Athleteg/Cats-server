use thiserror::Error;
use cats::{common, config, domain};

#[derive(Debug, Error)]
pub(super) enum CreateAdminError {
    #[error("failed to load configuration")]
    Config(#[source] config::ConfigError),

    #[error("input failed")]
    Input(#[source] std::io::Error),

    #[error("passwords do not match")]
    PasswordsNotMatched,

    #[error(transparent)]
    UsernameValidation(domain::UserNameParseError),

    #[error(transparent)]
    PasswordValidation(domain::NewPasswordParseError),

    #[error("password hashing failed")]
    Hash(#[source] common::PasswordError),

    #[error("failed to connect to the database")]
    Connect(#[source] sqlx::Error),

    #[error("failed to insert administrator (username may already exist)")]
    Insert(#[source] sqlx::Error),

    #[error("failed during task spawning")]
    SpawnBlocking(#[source] tokio::task::JoinError),
}
