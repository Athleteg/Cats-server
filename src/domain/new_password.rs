use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;

const MIN_CHARS: usize = 15;
const MAX_CHARS: usize = 128;
const MAX_BYTES: usize = 512; // 128 × max 4-byte UTF-8 scalar

#[derive(Debug, Error, serde::Serialize, serde::Deserialize)]
pub enum NewPasswordParseError {
    #[error("password input is too large")]
    TooLarge,

    #[error("password must contain at least {MIN_CHARS} chars")]
    TooShort,

    #[error("password must not exceed {MAX_CHARS} chars")]
    TooManyChars,
}

pub struct UserNewPassword(SecretString);

impl UserNewPassword {
    pub fn parse(input: SecretString) -> Result<Self, NewPasswordParseError> {
        let val = input.expose_secret();
        if val.len() > MAX_BYTES {
            return Err(NewPasswordParseError::TooLarge);
        }

        let chars = val.chars().count();

        if chars < MIN_CHARS {
            return Err(NewPasswordParseError::TooShort);
        }

        if chars > MAX_CHARS {
            return Err(NewPasswordParseError::TooManyChars);
        }

        Ok(Self(input))
    }
}

impl UserNewPassword {
    pub fn expose_to_str(&self) -> &str {
        self.0.expose_secret()
    }

    pub fn into_secret(self) -> SecretString {
        self.0
    }
}
