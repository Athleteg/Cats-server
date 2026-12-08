use crate::http::flash::{Flash, FlashLevel};
use std::borrow::Cow;

/// Shown on GET /admin/login. Set by login POST and by logout.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) enum LoginFlash {
    InvalidCredentials,
    LoggedOut,
}

impl Flash for LoginFlash {
    const SCOPE: &'static str = "admin.login";

    fn text(&self) -> Cow<'static, str> {
        match self {
            Self::InvalidCredentials => "Invalid username or password.".into(),
            Self::LoggedOut => "You have successfully logged out.".into(),
        }
    }

    fn level(&self) -> FlashLevel {
        match self {
            Self::InvalidCredentials => FlashLevel::Error,
            Self::LoggedOut => FlashLevel::Info,
        }
    }
}
