use super::user_email::{UserEmail, UserEmailParseError};
use super::user_name::{UserName, UserNameParseError};
use thiserror::Error;

/// Error returned when constructing a [`User`] from untrusted input fails.
///
/// The rejected username and email values are intentionally not stored in the
/// error because they may contain PII.
#[derive(Debug, Error)]
pub(crate) enum UserValidationError {
    /// The username failed validation.
    #[error("invalid username")]
    Username(#[from] UserNameParseError),

    /// The email address failed validation.
    #[error("invalid email address")]
    Email(#[from] UserEmailParseError),
}

/// Validated user data accepted by the application.
///
/// The contained username and email may identify a person and should not be logged unnecessarily.
pub(crate) struct User {
    username: UserName,
    email: UserEmail,
}

impl User {
    /// Parses and validates user data.
    ///
    /// # Errors
    ///
    /// Returns [`UserValidationError::Username`] if `username` is invalid.
    ///
    /// Returns [`UserValidationError::Email`] if `email` is invalid.
    pub(crate) fn new(username: &str, email: &str) -> Result<Self, UserValidationError> {
        let username = UserName::parse(username)?;
        let email = UserEmail::parse(email)?;
        Ok(Self { username, email })
    }
}

impl User {
    pub(crate) fn username(&self) -> &UserName {
        &self.username
    }

    pub(crate) fn email(&self) -> &UserEmail {
        &self.email
    }
}
