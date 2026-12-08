use crate::domain;
use actix_web::{HttpResponse, http, web};
use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;
use thiserror::Error;

/// Minimum interval between confirmation email enqueues for the same unconfirmed user.
const RESEND_COOLDOWN: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Error)]
pub(crate) enum RegisterError {
    #[error(transparent)]
    UserValidation(#[from] domain::UserValidationError),

    #[error(transparent)]
    Unexpected(#[from] RegisterUnexpectedError),
}

#[derive(Debug, Error)]
#[error("failed database operation during registration ({operation:?})")]
pub(crate) struct RegisterUnexpectedError {
    operation: RegisterDatabaseOperation,
    #[source]
    source: sqlx::Error,
}

impl RegisterUnexpectedError {
    fn database(operation: RegisterDatabaseOperation, source: sqlx::Error) -> Self {
        Self { operation, source }
    }
}

#[derive(Debug)]
enum RegisterDatabaseOperation {
    BeginTransaction,
    UpsertUser,
    LookupExistingPendingUser,
    EnqueueConfirmationEmail,
    CommitTransaction,
}

impl actix_web::ResponseError for RegisterError {
    fn status_code(&self) -> http::StatusCode {
        match self {
            RegisterError::UserValidation(_) => http::StatusCode::BAD_REQUEST,
            RegisterError::Unexpected(_) => http::StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        if let Self::Unexpected(err) = self {
            tracing::error!(error = ?err, "internal registration failure");
        }
        HttpResponse::build(self.status_code()).finish()
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct RegisterDTO {
    username: String,
    email: String,
}

impl TryFrom<RegisterDTO> for domain::User {
    type Error = domain::UserValidationError;

    fn try_from(value: RegisterDTO) -> Result<Self, Self::Error> {
        domain::User::new(&value.username, &value.email)
    }
}

/// Registers a user and enqueues a confirmation email atomically.
///
/// Always returns `200 OK` on valid input—even if the email or username already
/// exists—to prevent account enumeration.
#[tracing::instrument(name = "Adding the new user", skip_all)]
pub(crate) async fn register(
    form: web::Form<RegisterDTO>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, RegisterError> {
    let candidate = form.0.try_into()?;
    register_or_reenqueue(&candidate, &pg_pool).await?;
    Ok(HttpResponse::Ok().finish())
}

async fn register_or_reenqueue(user: &domain::User, pg_pool: &PgPool) -> Result<(), RegisterError> {
    let mut tx = pg_pool.begin().await.map_err(|e| {
        RegisterUnexpectedError::database(RegisterDatabaseOperation::BeginTransaction, e)
    })?;

    if let Some(user_id) = try_insert_new_user(user, &mut tx)
        .await
        .map_err(|e| RegisterUnexpectedError::database(RegisterDatabaseOperation::UpsertUser, e))?
    {
        enqueue_confirmation_email(&mut tx, user_id, user.email().expose_to_str())
            .await
            .map_err(|e| {
                RegisterUnexpectedError::database(
                    RegisterDatabaseOperation::EnqueueConfirmationEmail,
                    e,
                )
            })?;

        tx.commit().await.map_err(|e| {
            RegisterUnexpectedError::database(RegisterDatabaseOperation::CommitTransaction, e)
        })?;
        tracing::info!("new pending user registered and confirmation email queued");
        return Ok(());
    }

    // `$1::text::citext` is required, not cosmetic: sqlx binds `$1` as TEXT, and
    // `citext = text` resolves to TEXT equality (citext -> text is an IMPLICIT cast).
    // That makes the lookup case-sensitive AND prevents use of the citext unique index.
    // Casting the parameter keeps the comparison citext = citext, consistent with the
    // unique constraint that just reported the conflict.
    let pending_user = sqlx::query!(
        r#"
        SELECT
            u.id,
            u.email::text AS "email!"
        FROM users AS u
        WHERE u.email = $1::text::citext
            AND u.status = 'pending_confirmation'
            AND NOT EXISTS (
                SELECT 1
                FROM user_confirmation_emails AS e
                WHERE e.user_id = u.id
                    AND (
                        e.status IN ('pending', 'processing')
                        OR e.created_at > now() - make_interval(secs => $2)
                    )
            )
        FOR NO KEY UPDATE OF u SKIP LOCKED
        "#,
        user.email().expose_to_str(),
        RESEND_COOLDOWN.as_secs_f64()
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| {
        RegisterUnexpectedError::database(RegisterDatabaseOperation::LookupExistingPendingUser, e)
    })?;

    // Outcome only, no PII. The HTTP response is identical either way (anti-enumeration),
    // so this event is the only place a silent no-op is visible.
    tracing::debug!(
        requeued = pending_user.is_some(),
        "registration conflict handled"
    );

    if let Some(pending_user) = pending_user {
        // Queue the STORED address, never the submitted one: the worker's eligibility
        // check compares `users.email::text = recipient_email` exactly.
        enqueue_confirmation_email(&mut tx, pending_user.id, &pending_user.email)
            .await
            .map_err(|e| {
                RegisterUnexpectedError::database(
                    RegisterDatabaseOperation::EnqueueConfirmationEmail,
                    e,
                )
            })?;
    }

    tx.commit().await.map_err(|e| {
        RegisterUnexpectedError::database(RegisterDatabaseOperation::CommitTransaction, e)
    })?;
    Ok(())
}

async fn try_insert_new_user(
    user: &domain::User,
    tx: &mut Transaction<'_, Postgres>,
) -> Result<Option<uuid::Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO users (email, username, status)
        VALUES ($1, $2, 'pending_confirmation')
        ON CONFLICT DO NOTHING
        RETURNING id
        "#,
        user.email().expose_to_str(),
        user.username().as_str(),
    )
    .fetch_optional(&mut **tx)
    .await
}

async fn enqueue_confirmation_email(
    tx: &mut Transaction<'_, Postgres>,
    user_id: uuid::Uuid,
    recipient_email: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO user_confirmation_emails (user_id, recipient_email)
        VALUES ($1, $2)
        ON CONFLICT (user_id)
        WHERE user_id IS NOT NULL 
            AND status IN ('pending', 'processing')
        DO NOTHING
        "#,
        user_id,
        recipient_email
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
