use thiserror::Error;

const MAX_USERNAME_CHAR_COUNT: usize = 256;
const FORBIDDEN_CHARS: [char; 9] = ['/', '(', ')', '"', '<', '>', '\\', '{', '}'];

/// Error returned when parsing a [`UserName`] fails.
///
/// The rejected username value is intentionally not stored in the error because it may contain PII.
#[derive(Debug, Error)]
pub enum UserNameParseError {
    #[error("empty username.")]
    Empty,

    #[error("too long username.")]
    TooLong,

    #[error("username contains invalid chars.")]
    ContainsInvalidCharacters,
}

/// Username accepted by the application.
///
/// Usernames may identify a person and should not be logged unnecessarily.
pub struct UserName(String);

impl UserName {
    /// Parses and validates a username.
    ///
    /// Leading and trailing whitespace is ignored.
    ///
    /// # Errors
    ///
    /// Returns [`UserNameParseError::Empty`] if the username is empty after
    /// trimming whitespace.
    ///
    /// Returns [`UserNameParseError::TooLong`] if the username exceeds
    /// [`MAX_USERNAME_CHAR_COUNT`] Unicode scalar values.
    ///
    /// Returns [`UserNameParseError::ContainsInvalidCharacters`] if the username
    /// contains forbidden or control characters.
    pub fn parse(input: &str) -> Result<Self, UserNameParseError> {
        let input = input.trim();
        let is_empty = input.is_empty();

        if is_empty {
            return Err(UserNameParseError::Empty);
        }

        let is_too_long =
            input.chars().take(MAX_USERNAME_CHAR_COUNT + 1).count() > MAX_USERNAME_CHAR_COUNT;

        if is_too_long {
            return Err(UserNameParseError::TooLong);
        }

        let contains_forbidden_chars = input
            .chars()
            .any(|ch| FORBIDDEN_CHARS.contains(&ch) || ch.is_control());

        if contains_forbidden_chars {
            return Err(UserNameParseError::ContainsInvalidCharacters);
        }

        Ok(Self(input.to_string()))
    }

    /// Returns the username as a string slice.
    ///
    /// # Security
    ///
    /// Avoid logging the returned value unless PII logging is explicitly acceptable.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_string_rejected() {
        let res = "";
        assert!(matches!(
            UserName::parse(res),
            Err(UserNameParseError::Empty)
        ));
    }

    #[test]
    fn whitespace_only_name_rejected() {
        let res = " ";
        assert!(matches!(
            UserName::parse(res),
            Err(UserNameParseError::Empty)
        ));
    }

    #[test]
    fn name_longer_than_256_chars_rejected() {
        let res = "A".repeat(MAX_USERNAME_CHAR_COUNT + 1);
        assert!(matches!(
            UserName::parse(&res),
            Err(UserNameParseError::TooLong)
        ));
    }

    #[test]
    fn name_contained_invalid_chars_rejected() {
        for char in FORBIDDEN_CHARS {
            let res = char.to_string();
            assert!(matches!(
                UserName::parse(&res),
                Err(UserNameParseError::ContainsInvalidCharacters)
            ));
        }
    }

    #[test]
    fn name_with_control_chars_is_rejected() {
        let input = "Ursula\nLe Guin";
        assert!(matches!(
            UserName::parse(input),
            Err(UserNameParseError::ContainsInvalidCharacters)
        ));
    }

    #[test]
    fn name_with_256_chars_accepted() {
        let res = "A".repeat(MAX_USERNAME_CHAR_COUNT);
        assert!(UserName::parse(&res).is_ok(), "Expected OK, got Err.");
    }

    #[test]
    fn valid_name_after_sanitising_accepted() {
        let res = "Ursula Le Guin";
        assert!(UserName::parse(res).is_ok(), "Expected OK, got Err.");
    }

    #[test]
    fn name_with_leading_trailing_whitespaces_accepted() {
        let input = "   Ursula Le Guin     ";
        let res = UserName::parse(input).unwrap();
        assert_eq!(res.as_str(), "Ursula Le Guin")
    }
}
