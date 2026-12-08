use super::super::authorisation_error::{AuthorisationError, InternalAuthorisationError};
use super::authorised_admin::AuthorisedAdmin;
use sqlx::PgPool;

#[tracing::instrument(name = "Authorising admin user", skip_all)]
pub(crate) async fn require_admin_access(
    admin_id: uuid::Uuid,
    candidate_session_epoch: i32,
    pg_pool: &PgPool,
) -> Result<AuthorisedAdmin, AuthorisationError> {
    let (username, stored_session_epoch) = get_admin_username_and_epoch(admin_id, pg_pool).await?;

    if stored_session_epoch != candidate_session_epoch {
        return Err(AuthorisationError::SessionRevoked);
    }

    Ok(AuthorisedAdmin::new(
        admin_id,
        &username,
        stored_session_epoch,
    ))
}

#[tracing::instrument(name = "Fetching admin user", skip_all)]
async fn get_admin_username_and_epoch(
    admin_id: uuid::Uuid,
    pg_pool: &PgPool,
) -> Result<(String, i32), AuthorisationError> {
    let stored_row = sqlx::query!(
        r#"
        SELECT username, session_epoch
        FROM admin_users
        WHERE id = $1
        "#,
        admin_id
    )
    .fetch_optional(pg_pool)
    .await
    .map_err(InternalAuthorisationError::database)?
    .ok_or(AuthorisationError::UserNotExist)?;

    Ok((stored_row.username, stored_row.session_epoch))
}
