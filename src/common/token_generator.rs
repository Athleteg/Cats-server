use rand::distr::{Alphanumeric, SampleString};
use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Length of a [`Token`].
#[derive(Clone, Copy)]
pub(crate) enum TokenLength {
    /// 25 ASCII alphanumeric chars.
    Chars25,
}

impl TokenLength {
    fn as_usize(self) -> usize {
        match self {
            Self::Chars25 => 25,
        }
    }
}

/// Error returned when parsing a [`Token`] fails.
#[derive(Debug, Error)]
pub(crate) enum TokenParseError {
    #[error(transparent)]
    InvalidLength(InvalidLengthError),

    #[error("failed to parse token as it must contain only ASCII alphanumeric chars.")]
    InvalidChars,
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InvalidLengthError(InvalidLengthErrorRepr);

impl InvalidLengthError {
    fn new(expected: usize, received: usize) -> Self {
        Self(InvalidLengthErrorRepr { expected, received })
    }
}

#[derive(Debug, Error)]
#[error("failed to parse token due to invalid length: expected {expected}, got: {received}")]
struct InvalidLengthErrorRepr {
    expected: usize,
    received: usize,
}

/// A bearer token.
///
/// The raw token should not be logged or persisted. Store only its [`TokenHash`].
pub(crate) struct Token(SecretString);

impl Token {
    /// Generates a random TokenLength-long case-sensitive ASCII alphanumeric token.
    pub(crate) fn generate(token_len: TokenLength) -> Self {
        Self(SecretString::from(
            Alphanumeric.sample_string(&mut rand::rng(), token_len.as_usize()),
        ))
    }

    /// Parses a token received from an external source.
    ///
    /// # Errors
    ///
    /// Returns [`TokenParseError::InvalidLength`] if the token length does not
    /// match `token_len`.
    ///
    /// Returns [`TokenParseError::InvalidChars`] if the token contains characters
    /// outside `[A-Za-z0-9]`.
    pub(crate) fn parse(input: &str, token_len: TokenLength) -> Result<Self, TokenParseError> {
        if input.len() != token_len.as_usize() {
            return Err(TokenParseError::InvalidLength(InvalidLengthError::new(
                token_len.as_usize(),
                input.len(),
            )));
        }

        if !input.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(TokenParseError::InvalidChars);
        }

        Ok(Self(SecretString::from(input)))
    }
}

impl Token {
    /// Returns the SHA-256 hash of this token.
    ///
    /// This hash is suitable for persistence instead of the raw token.
    pub(crate) fn hash_token(&self) -> TokenHash {
        TokenHash::new(Sha256::digest(self.0.expose_secret().as_bytes()).into())
    }

    /// Exposes the raw token.
    ///
    /// # Security
    ///
    /// Do not log the returned value.
    pub(crate) fn expose_to_str(&self) -> &str {
        self.0.expose_secret()
    }
}

/// SHA-256 hash of a [`Token`].
///
/// This type exists to avoid passing raw byte arrays where a token hash is
/// expected.
pub(crate) struct TokenHash([u8; 32]);

impl TokenHash {
    fn new(input: [u8; 32]) -> Self {
        Self(input)
    }
}

impl TokenHash {
    /// Returns hash bytes.
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}
