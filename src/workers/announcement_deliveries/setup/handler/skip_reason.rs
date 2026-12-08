use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AnnouncementHandlerSkipReason {
    #[error("recipient no longer exists or is not eligible")]
    RecipientIneligible,

    #[error("recipient email was redacted")]
    EmailRedacted,

    #[error("recipient email is invalid")]
    InvalidEmail,
}
