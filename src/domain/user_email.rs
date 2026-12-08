use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;
use validator::ValidateEmail;

const MAX_EMAIL_BYTES: usize = 320; // keep in sync with users_email_size_bytes_chk

/// Error returned when parsing a [`UserEmail`] fails.
///
/// The rejected email value is intentionally not stored in the error because it may contain PII.
#[derive(Debug, Error)]
#[error("invalid email address.")]
pub(crate) struct UserEmailParseError;

/// Email address accepted by the application.
///
/// Email addresses are personally identifiable information and should not be logged unnecessarily.
#[derive(Debug)]
pub(crate) struct UserEmail(SecretString);

impl UserEmail {
    /// Parses and validates an email address.
    ///
    /// Validation is delegated to the [`validator`] crate.
    ///
    /// # Errors
    ///
    /// Returns [`UserEmailParseError`] if `input` is not a valid email address.
    pub(crate) fn parse(input: &str) -> Result<Self, UserEmailParseError> {
        let input = input.trim();
        if input.len() <= MAX_EMAIL_BYTES && input.validate_email() {
            Ok(Self(SecretString::from(input)))
        } else {
            Err(UserEmailParseError)
        }
    }
}

impl UserEmail {
    /// Exposes the email.
    ///
    /// # Security
    ///
    /// Do not log the returned value.
    pub(crate) fn expose_to_str(&self) -> &str {
        self.0.expose_secret()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::{Fake, faker};
    use rand::SeedableRng;

    #[derive(Debug, Clone)]
    struct ValidEmailFixture(String);
    impl quickcheck::Arbitrary for ValidEmailFixture {
        fn arbitrary(g: &mut quickcheck::Gen) -> Self {
            let mut seed_rng = rand::rngs::StdRng::seed_from_u64(u64::arbitrary(g));
            Self(faker::internet::en::SafeEmail().fake_with_rng(&mut seed_rng))
        }
    }

    #[test]
    fn email_empty_string_rejected() {
        let res = "";
        assert!(UserEmail::parse(res).is_err(), "Expected ERR, got {res:?}")
    }

    #[test]
    fn email_missed_at_symbol_rejected() {
        let res = "ursuladomain.com";
        assert!(UserEmail::parse(res).is_err(), "Expected ERR, got {res:?}")
    }

    #[test]
    fn email_missed_subject_rejected() {
        let res = "@domain.com";
        assert!(UserEmail::parse(res).is_err(), "Expected ERR, got {res:?}")
    }

    #[test]
    fn email_parse_error_does_not_expose_rejected_email() {
        let input = "some_email";
        let err = UserEmail::parse(input).expect_err("email should be invalid.");
        assert!(!err.to_string().contains(input));
    }

    #[test]
    fn email_with_whitespaces_is_parsed_successfully() {
        let res = "  ursula@domain.com   ";
        assert!(UserEmail::parse(res).is_ok())
    }

    #[quickcheck_macros::quickcheck]
    fn valid_emails_are_parsed_successfully(input: ValidEmailFixture) -> bool {
        UserEmail::parse(&input.0).is_ok()
    }
}
