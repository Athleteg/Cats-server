use super::email_sender_error::EmailSenderError;
use crate::domain;

/// Sends emails.
///
/// Implementations may either send emails over the network or suppress delivery,
/// depending on the environment.
pub(crate) trait EmailSender: Send + Sync + 'static {
    /// Sends an email.
    ///
    /// # Errors
    ///
    /// Returns [`EmailSenderError`] if the email could not be sent.
    ///
    /// # Security
    ///
    /// `recipient`, `subject`, `html_content`, and `plain_content` may contain PII
    /// or bearer tokens. Do not log them unless explicitly allowed for local development.
    async fn send_email(
        &self,
        recipient: &domain::UserEmail,
        subject: &str,
        html_content: &str,
        plain_content: &str,
    ) -> Result<(), EmailSenderError>;
}
