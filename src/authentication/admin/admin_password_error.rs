use super::super::password::PasswordProcessingError;
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AdminPasswordChangeError {
    #[error("the current password is incorrect")]
    InvalidCurrentPassword,

    #[error("the admin password changed concurrently or was removed")]
    PasswordChangeConflict,

    #[error("password hashing subsystem is overloaded")]
    Overloaded,

    #[error(transparent)]
    Internal(#[from] InternalAdminPasswordChangeError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InternalAdminPasswordChangeError(InternalAdminPasswordChangeErrorRepr);

impl InternalAdminPasswordChangeError {
    pub(super) fn load_credentials(source: sqlx::Error) -> Self {
        Self(InternalAdminPasswordChangeErrorRepr::LoadCredentials { source })
    }

    pub(super) fn update_credentials(source: sqlx::Error) -> Self {
        Self(InternalAdminPasswordChangeErrorRepr::UpdateCredentials { source })
    }

    pub(super) fn password_process(source: PasswordProcessingError) -> Self {
        Self(InternalAdminPasswordChangeErrorRepr::Password { source })
    }
}

#[derive(Debug, Error)]
enum InternalAdminPasswordChangeErrorRepr {
    #[error("failed to load the admin password hash")]
    LoadCredentials {
        #[source]
        source: sqlx::Error,
    },

    #[error("failed to update the admin password hash")]
    UpdateCredentials {
        #[source]
        source: sqlx::Error,
    },

    #[error("failed to process the admin password")]
    Password {
        #[source]
        source: PasswordProcessingError,
    },
}
