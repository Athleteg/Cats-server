use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum ConfirmationSkipReason {
    #[error("recipient email was redacted")]
    EmailRedacted,

    #[error("user no longer exists or is already confirmed")]
    UserIneligible,

    #[error("recipient email is invalid")]
    InvalidEmail,
}
