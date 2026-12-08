use super::request_error::IdempotencyRequestError;
use thiserror::Error;

const VALID_RANGE: std::ops::RangeInclusive<usize> = 1..=255;

#[derive(Debug, Error)]
pub(crate) enum IdempotencyKeyError {
    #[error("idempotency key must contain between 1 and 255 bytes")]
    InvalidLength,

    #[error("idempotency key must contain only visible ASCII chars")]
    InvalidChars,
}

pub(crate) struct IdempotencyKey(String);

impl IdempotencyKey {
    pub(crate) fn parse_key(value: String) -> Result<Self, IdempotencyRequestError> {
        Self::try_from(value).map_err(IdempotencyRequestError::InvalidKey)
    }
}

impl TryFrom<String> for IdempotencyKey {
    type Error = IdempotencyKeyError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !VALID_RANGE.contains(&value.len()) {
            return Err(IdempotencyKeyError::InvalidLength);
        }

        if !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(IdempotencyKeyError::InvalidChars);
        }

        Ok(Self(value))
    }
}

impl AsRef<str> for IdempotencyKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_and_alphabet() {
        assert!(matches!(
            IdempotencyKey::try_from(String::new()),
            Err(IdempotencyKeyError::InvalidLength)
        ));
        assert!(IdempotencyKey::try_from("a".repeat(255)).is_ok());
        assert!(matches!(
            IdempotencyKey::try_from("a".repeat(256)),
            Err(IdempotencyKeyError::InvalidLength)
        ));
        assert!(matches!(
            IdempotencyKey::try_from("a b".to_owned()),
            Err(IdempotencyKeyError::InvalidChars)
        ));
        assert!(matches!(
            IdempotencyKey::try_from("ключ".to_owned()),
            Err(IdempotencyKeyError::InvalidChars)
        ));
    }
}
