use crate::common;
use secrecy::SecretString;
use std::sync::{Arc, LazyLock};
use thiserror::Error;
use tokio::sync::Semaphore;

/// Bounds concurrent Argon2 runs (~19 MiB + one blocking thread each).
static ARGON2_PERMITS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get());
    Arc::new(Semaphore::new(n))
});

const ARGON2_ACQUIRE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Error)]
pub(super) enum PasswordProcessingError {
    #[error("password hashing subsystem is overloaded")]
    Overloaded,

    #[error("password processing failed")]
    Password(#[source] common::PasswordError),

    #[error("password blocking task failed")]
    BlockingTask(#[source] tokio::task::JoinError),
}

pub(super) enum CredentialVerification {
    Verified(uuid::Uuid),
    Invalid,
}

#[tracing::instrument(name = "Validating user credentials", skip_all)]
pub(super) async fn verify_credentials(
    stored_user: Option<(uuid::Uuid, SecretString)>,
    candidate_password: SecretString,
) -> Result<CredentialVerification, PasswordProcessingError> {
    // This a deliberate choice to introduce a defense against timing attack.
    let (stored_user_id, stored_password_hash) = match stored_user {
        Some((user_id, password_hash)) => (Some(user_id), password_hash),
        None => (None, SecretString::from(common::DUMMY_PASSWORD_HASH)),
    };

    let current_span = tracing::Span::current();
    let is_password_verified = run_spawn_blocking(move || {
        current_span.in_scope(|| verify_password_hash(stored_password_hash, candidate_password))
    })
    .await?;

    match (stored_user_id, is_password_verified) {
        (Some(user_id), true) => Ok(CredentialVerification::Verified(user_id)),
        // This intentionally covers both:
        // - unknown user
        // - incorrect password
        _ => Ok(CredentialVerification::Invalid),
    }
}

pub(super) async fn hash_password(
    password: SecretString,
) -> Result<SecretString, PasswordProcessingError> {
    run_spawn_blocking(move || common::hash_password(password)).await
}

#[tracing::instrument(
    name = "Verifying the user password hash",
    skip_all,
    fields(performance_timing = true)
)]
fn verify_password_hash(
    expected_password_hash: SecretString,
    candidate_password: SecretString,
) -> Result<bool, common::PasswordError> {
    common::verify_password_hash(expected_password_hash, candidate_password)
}

async fn run_spawn_blocking<T, F>(f: F) -> Result<T, PasswordProcessingError>
where
    F: FnOnce() -> Result<T, common::PasswordError> + Send + 'static,
    T: Send + 'static,
{
    let permit = tokio::time::timeout(
        ARGON2_ACQUIRE_TIMEOUT,
        Arc::clone(&ARGON2_PERMITS).acquire_owned(),
    )
    .await
    .map_err(|_| PasswordProcessingError::Overloaded)?
    .expect("static semaphore is never closed");

    tokio::task::spawn_blocking(move || {
        let _permit = permit; // released when hashing ends, even if the caller was cancelled
        f()
    })
    .await
    .map_err(PasswordProcessingError::BlockingTask)?
    .map_err(PasswordProcessingError::Password)
}
