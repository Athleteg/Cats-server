use crate::domain;
use thiserror::Error;

/// Error returned when constructing an email client fails.
#[derive(Debug, Error)]
pub enum EmailClientError {
    #[error("invalid email client base URL")]
    InvalidBaseUrl(#[source] url::ParseError),

    #[error(transparent)]
    InvalidSenderEmail(#[from] InvalidSenderEmailRepr),

    #[error("invalid email endpoint URL")]
    InvalidEmailEndpoint(#[source] url::ParseError),

    #[error("failed to create HTTP email client")]
    HttpClientCreation(#[source] reqwest::Error),
}

#[derive(Debug, Error)]
#[error("invalid sender email address")]
pub struct InvalidSenderEmailRepr(#[source] domain::UserEmailParseError);

impl InvalidSenderEmailRepr {
    pub(super) fn invalid_email(source: domain::UserEmailParseError) -> Self {
        Self(source)
    }
}
