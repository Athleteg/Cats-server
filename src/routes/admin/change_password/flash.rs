use crate::{
    domain,
    http::flash::{Flash, FlashLevel},
};
use std::borrow::Cow;

/// Shown on GET /admin/password.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) enum PasswordFlash {
    Changed,
    CurrentPasswordIncorrect,
    NewPasswordsMismatch,
    NewPasswordInvalid(domain::NewPasswordParseError),
    ChangeConflict,
}

impl Flash for PasswordFlash {
    const SCOPE: &'static str = "admin.password";

    fn text(&self) -> Cow<'static, str> {
        match self {
            Self::Changed => "Your password has been changed.".into(),
            Self::CurrentPasswordIncorrect => "The current password is incorrect.".into(),
            Self::NewPasswordsMismatch => {
                "You entered two different new passwords - the field values must match.".into()
            }
            Self::NewPasswordInvalid(err) => format!("Invalid new password: {err}.").into(),
            Self::ChangeConflict => {
                "Your password changed while this request was being processed. Please try again."
                    .into()
            }
        }
    }

    fn level(&self) -> FlashLevel {
        match self {
            Self::Changed => FlashLevel::Info,
            _ => FlashLevel::Error,
        }
    }
}
