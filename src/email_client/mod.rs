mod client;
mod email_client_error;
mod email_sender;
mod email_sender_error;

pub use client::EmailClient;
pub use email_client_error::EmailClientError;
pub(super) use email_sender::EmailSender;
pub(super) use email_sender_error::{EmailFailureKind, EmailSenderError};
