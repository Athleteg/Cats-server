use super::super::password;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AdminAuthenticationError {
    #[error("invalid username or password")]
    InvalidCredentials,

    #[error("password hashing subsystem is overloaded")]
    Overloaded,

    #[error(transparent)]
    Internal(#[from] InternalAdminAuthenticationError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InternalAdminAuthenticationError(InternalAdminAuthenticationErrorRepr);

impl InternalAdminAuthenticationError {
    pub(super) fn database(source: sqlx::Error) -> Self {
        Self(InternalAdminAuthenticationErrorRepr::Database { source })
    }

    pub(super) fn password(source: password::PasswordProcessingError) -> Self {
        Self(InternalAdminAuthenticationErrorRepr::Password { source })
    }
}

#[derive(Debug, Error)]
enum InternalAdminAuthenticationErrorRepr {
    #[error("failed to fetch admin credentials")]
    Database {
        #[source]
        source: sqlx::Error,
    },

    #[error("failed to process admin password")]
    Password {
        #[source]
        source: password::PasswordProcessingError,
    },
}
