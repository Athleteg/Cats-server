use thiserror::Error;

#[derive(Debug, Error)]
#[error("invalid or expired CSRF token")]
pub(crate) struct CsrfError;

#[derive(Debug, Error)]
pub(crate) enum CsrfKeyError {
    #[error("application master key must contain at least 32 bytes")]
    TooShort,
}
