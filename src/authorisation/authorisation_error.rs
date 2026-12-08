use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AuthorisationError {
    #[error("user does not exist")]
    UserNotExist,

    #[error("session was revoked")]
    SessionRevoked,

    #[error(transparent)]
    Internal(#[from] InternalAuthorisationError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InternalAuthorisationError(InternalAuthorisationErrorRepr);

impl InternalAuthorisationError {
    pub(super) fn database(source: sqlx::Error) -> Self {
        Self(InternalAuthorisationErrorRepr::Database { source })
    }
}

#[derive(Debug, Error)]
enum InternalAuthorisationErrorRepr {
    #[error("failed to fetch stored admin credentials")]
    Database {
        #[source]
        source: sqlx::Error,
    },
}
