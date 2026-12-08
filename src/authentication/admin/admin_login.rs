use super::super::{credentials::Credentials, password};
use super::admin_login_error::{AdminAuthenticationError, InternalAdminAuthenticationError};
use secrecy::SecretString;
use sqlx::PgPool;

// Login case
pub(crate) async fn authenticate_admin(
    credentials: Credentials,
    pg_pool: &PgPool,
) -> Result<(uuid::Uuid, i32), AdminAuthenticationError> {
    let row = sqlx::query!(
        r#"
        SELECT id, password_hash, session_epoch
        FROM admin_users
        WHERE username = $1 
        "#,
        credentials.username()
    )
    .fetch_optional(pg_pool)
    .await
    .map_err(InternalAdminAuthenticationError::database)?;

    let session_epoch = row.as_ref().map(|r| r.session_epoch);
    let stored_admin = row.map(|row| (row.id, SecretString::from(row.password_hash)));

    let verified = password::verify_credentials(stored_admin, credentials.password())
        .await
        .map_err(|err| match err {
            password::PasswordProcessingError::Overloaded => AdminAuthenticationError::Overloaded,
            other => InternalAdminAuthenticationError::password(other).into(),
        })?;

    match (verified, session_epoch) {
        (password::CredentialVerification::Verified(admin_id), Some(session_epoch)) => {
            Ok((admin_id, session_epoch))
        }
        _ => Err(AdminAuthenticationError::InvalidCredentials),
    }
}

// pub(crate) async fn reauthenticate_admin(
//     admin_id: uuid::Uuid,
//     candidate_password: SecretString,
//     pg_pool: &PgPool,
// ) -> Result<(), AuthenticationError> {
//     let stored_user = sqlx::query!(
//         r#"
//         SELECT password_hash
//         FROM admin_users
//         WHERE id = $1
//         "#,
//         admin_id
//     )
//     .fetch_optional(pg_pool)
//     .await
//     .map_err(InternalAuthenticationError::database)?
//     .map(|r| (admin_id, SecretString::from(r.password_hash)));

//     password::verify_credentials(stored_user, candidate_password)
//         .await
//         .map(|_| ())
// }
