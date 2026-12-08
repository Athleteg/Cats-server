use crate::{
    email_client::{EmailFailureKind, EmailSenderError},
    jobs::{JobFailureKind, JobHandlerError},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum ConfirmationHandlerError {
    #[error("failed to load confirmation email job")]
    LoadPayload(#[source] sqlx::Error),

    #[error("failed to store email verification token hash")]
    StoreToken(#[source] sqlx::Error),

    #[error("failed to build confirmation URL")]
    InvalidConfirmationUrl(#[source] url::ParseError),

    #[error("email provider request failed")]
    EmailProvider(#[source] EmailSenderError),
}

impl JobHandlerError for ConfirmationHandlerError {
    fn kind(&self) -> JobFailureKind {
        match self {
            Self::LoadPayload(_) | Self::StoreToken(_) => JobFailureKind::Transient,
            Self::InvalidConfirmationUrl(_) => JobFailureKind::Permanent,
            Self::EmailProvider(err) => match err.kind() {
                EmailFailureKind::Transient => JobFailureKind::Transient,
                EmailFailureKind::Permanent => JobFailureKind::Permanent,
            },
        }
    }

    fn safe_message(&self) -> &'static str {
        match self {
            Self::LoadPayload(_) => "failed to load confirmation email payload",
            Self::StoreToken(_) => "failed to persist verification token hash",
            Self::InvalidConfirmationUrl(_) => "invalid application base URL for confirmation link",
            Self::EmailProvider(_) => "email provider request failed",
        }
    }
}
