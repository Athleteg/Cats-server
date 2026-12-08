use crate::{
    email_client::{EmailFailureKind, EmailSenderError},
    jobs::{JobFailureKind, JobHandlerError},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum AnnouncementHandlerError {
    #[error("failed to load delivery payload")]
    LoadPayload(#[source] sqlx::Error),

    #[error("email provider request failed")]
    EmailProvider(#[source] EmailSenderError),
}

impl JobHandlerError for AnnouncementHandlerError {
    fn kind(&self) -> JobFailureKind {
        match self {
            // SQL/database failures are generally retryable.
            Self::LoadPayload(_) => JobFailureKind::Transient,

            Self::EmailProvider(err) => match err.kind() {
                EmailFailureKind::Transient => JobFailureKind::Transient,
                EmailFailureKind::Permanent => JobFailureKind::Permanent,
            },
        }
    }

    fn safe_message(&self) -> &'static str {
        match self {
            Self::LoadPayload(_) => "failed to load announcement delivery",
            Self::EmailProvider(_) => "email provider request failed",
        }
    }
}
