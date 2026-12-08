use super::super::password::{self, PasswordProcessingError};
use super::admin_password_error::{AdminPasswordChangeError, InternalAdminPasswordChangeError};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;

pub(crate) async fn change_admin_password(
    admin_id: uuid::Uuid,
    expected_session_epoch: i32,
    current_password: SecretString,
    new_password: SecretString,
    pg_pool: &PgPool,
) -> Result<i32, AdminPasswordChangeError> {
    let row = sqlx::query!(
        r#"
        SELECT password_hash, session_epoch
        FROM admin_users
        WHERE id = $1
        "#,
        admin_id
    )
    .fetch_optional(pg_pool)
    .await
    .map_err(InternalAdminPasswordChangeError::load_credentials)?;

    let (stored_epoch, stored_user) = match row {
        Some(r) => (
            Some(r.session_epoch),
            Some((admin_id, SecretString::from(r.password_hash))),
        ),
        None => (None, None),
    };

    // Always run Argon2 verification (even if row missing/stale) to prevent timing leaks.
    let verified = password::verify_credentials(stored_user, current_password)
        .await
        .map_err(map_pw_err)?;

    match (verified, stored_epoch) {
        (password::CredentialVerification::Verified(_), Some(epoch))
            if epoch == expected_session_epoch => {}
        (password::CredentialVerification::Verified(_), _) => {
            return Err(AdminPasswordChangeError::PasswordChangeConflict);
        }
        (password::CredentialVerification::Invalid, _) => {
            return Err(AdminPasswordChangeError::InvalidCurrentPassword);
        }
    }

    let new_password_hash = password::hash_password(new_password)
        .await
        .map_err(map_pw_err)?;

    let updated = sqlx::query!(
        r#"
        UPDATE admin_users
        SET password_hash = $1,
            session_epoch = CASE
                WHEN session_epoch = 2147483647 THEN 1
                ELSE session_epoch + 1
            END
        WHERE id = $2
            AND session_epoch = $3
        RETURNING session_epoch
        "#,
        new_password_hash.expose_secret(),
        admin_id,
        expected_session_epoch
    )
    .fetch_optional(pg_pool)
    .await
    .map_err(InternalAdminPasswordChangeError::update_credentials)?
    .ok_or(AdminPasswordChangeError::PasswordChangeConflict)?;

    Ok(updated.session_epoch)
}

fn map_pw_err(err: PasswordProcessingError) -> AdminPasswordChangeError {
    match err {
        PasswordProcessingError::Overloaded => AdminPasswordChangeError::Overloaded,
        other => InternalAdminPasswordChangeError::password_process(other).into(),
    }
}
