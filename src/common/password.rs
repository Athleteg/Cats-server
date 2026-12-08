use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;

pub(crate) static DUMMY_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$DW458TMLRPVFYcBCWu36MA$3iq+U2UhbPRQo54D+/RrnzqlOqcqiKV/rvFOzJsbZwA";

#[derive(Debug, Error)]
pub enum PasswordError {
    #[error("stored password hash is invalid")]
    InvalidStoredPasswordHash(#[source] argon2::password_hash::Error),

    #[error("password verifier failed")]
    Verification(#[source] argon2::password_hash::Error),

    #[error("password hasher failed")]
    Hashing(#[source] argon2::password_hash::Error),
}

pub(crate) fn verify_password_hash(
    expected_password_hash: SecretString,
    candidate_password: SecretString,
) -> Result<bool, PasswordError> {
    let expected_password_hash = argon2::PasswordHash::new(expected_password_hash.expose_secret())
        .map_err(PasswordError::InvalidStoredPasswordHash)?;
    match default_argon2_instance().verify_password(
        candidate_password.expose_secret().as_bytes(),
        &expected_password_hash,
    ) {
        Ok(()) => Ok(true),
        // verification completed with a negative result.
        Err(argon2::password_hash::Error::Password) => Ok(false),
        // Verification could not be completed.
        Err(source) => Err(PasswordError::Verification(source)),
    }
}

pub fn hash_password(password: SecretString) -> Result<SecretString, PasswordError> {
    let salt =
        argon2::password_hash::SaltString::generate(&mut argon2::password_hash::rand_core::OsRng);
    let password_hash = default_argon2_instance()
        .hash_password(password.expose_secret().as_bytes(), &salt)
        .map_err(PasswordError::Hashing)?
        .to_string();
    Ok(SecretString::from(password_hash))
}

fn default_argon2_instance<'a>() -> Argon2<'a> {
    // DEFAULT_M_COST: u32 = 19 * 1024;
    // DEFAULT_T_COST: u32 = 2;
    // DEFAULT_P_COST: u32 = 1;
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(19 * 1024, 2, 1, None).unwrap(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSW: &str = "the_great_dummy_password_who_does_not_know_what_it_is!";

    #[test]
    fn dummy_password_hash_is_valid() {
        // Arrange
        let expected_hash = argon2::PasswordHash::new(DUMMY_PASSWORD_HASH).expect(
            "Must be valid hash, if no, generate one and set the result to `DUMMY_PASSWORD_HASH`",
        );

        // Act
        let res = argon2::Argon2::default().verify_password(PASSW.as_bytes(), &expected_hash);

        // Assert
        assert!(res.is_ok())
    }

    #[test]
    fn non_valid_password_is_rejected() {
        // Arrange
        let expected_hash = argon2::PasswordHash::new(DUMMY_PASSWORD_HASH).expect(
            "Must be valid hash, if no, generate one and set the result to `DUMMY_PASSWORD_HASH`",
        );

        // Act
        let res = argon2::Argon2::default().verify_password(
            b"another-dummy_password_which-does-not-match",
            &expected_hash,
        );

        // Assert
        assert!(matches!(res, Err(argon2::password_hash::Error::Password))); // Assumed that verification has not passed due to mismatched passwords.
    }

    #[test]
    fn matching_password_produces_positive_verification() {
        // Act
        let result = verify_password_hash(
            SecretString::from(DUMMY_PASSWORD_HASH),
            SecretString::from(PASSW),
        )
        .expect("verification should complete");

        // Assert
        assert!(result);
    }

    #[test]
    fn wrong_password_produces_negative_verification() {
        // Act
        let result = verify_password_hash(
            SecretString::from(DUMMY_PASSWORD_HASH),
            SecretString::from("wrong-password"),
        )
        .expect("a password mismatch is not an internal error");

        // Assert
        assert!(!result);
    }

    #[test]
    fn malformed_stored_hash_is_an_internal_error() {
        // Act
        let result = verify_password_hash(
            SecretString::from("not-a-password-hash"),
            SecretString::from("candidate-password"),
        );

        // Assert
        assert_eq!(
            result.err().unwrap().to_string(),
            String::from("stored password hash is invalid")
        );
    }
}
