use crate::common;
use actix_web::{HttpResponse, http, web};
use sqlx::PgPool;
use thiserror::Error;

/// Error returned by the registration confirmation flow.
#[derive(Debug, Error)]
pub(crate) enum ConfirmUserRegistrationError {
    /// The received token has invalid syntax.
    #[error(transparent)]
    ParseReceivedToken(#[from] common::TokenParseError),

    /// The token is well-formed but cannot be used.
    #[error("registration token is invalid, expired, or already used.")]
    TokenUnavailable,

    /// An unexpected infrastructure failure occurred.
    #[error(transparent)]
    Unexpected(#[from] ConfirmUserRegistrationUnexpectedError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct ConfirmUserRegistrationUnexpectedError(
    ConfirmUserRegistrationUnexpectedErrorRepr,
);

impl ConfirmUserRegistrationUnexpectedError {
    fn database(source: sqlx::Error) -> Self {
        Self(ConfirmUserRegistrationUnexpectedErrorRepr::Database { source })
    }
}

#[derive(Debug, Error)]
enum ConfirmUserRegistrationUnexpectedErrorRepr {
    #[error("failed to confirm registration in DB.")]
    Database {
        #[source]
        source: sqlx::Error,
    },
}

impl actix_web::ResponseError for ConfirmUserRegistrationError {
    fn status_code(&self) -> actix_web::http::StatusCode {
        match self {
            Self::ParseReceivedToken(_) | Self::TokenUnavailable => http::StatusCode::BAD_REQUEST,
            Self::Unexpected(_) => http::StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Query parameters accepted by the registration confirmation endpoint.
#[derive(serde::Deserialize)]
pub(crate) struct RegisterConfirmationParams {
    registration_token: String,
}

/// Confirms a pending user registration using an email verification token.
///
/// The raw token is received from the query string, hashed, and matched against
/// stored verification token hashes.
///
/// # Errors
///
/// Returns [`ConfirmUserRegistrationError::ParseReceivedToken`] if the token
/// has invalid format.
///
/// Returns [`ConfirmUserRegistrationError::TokenUnavailable`] if the token is
/// invalid, expired, already used, or the user is not pending confirmation.
///
/// Returns [`ConfirmUserRegistrationError::Unexpected`] if the database
/// operation fails.
///
/// # Security
///
/// The registration token is a bearer secret. Do not log the raw query string,
/// confirmation URL, raw token, or token hash.
#[tracing::instrument(name = "Confirming user registration", skip_all)]
pub(crate) async fn confirm_new_user_registration(
    params: web::Query<RegisterConfirmationParams>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, ConfirmUserRegistrationError> {
    let received_raw_token =
        common::Token::parse(&params.registration_token, common::TokenLength::Chars25)?;

    let is_confirmed = confirm_user_registration(&received_raw_token.hash_token(), &pg_pool)
        .await
        .map_err(ConfirmUserRegistrationUnexpectedError::database)?;

    if !is_confirmed {
        return Err(ConfirmUserRegistrationError::TokenUnavailable);
    }

    tracing::info!("User email verification has been confirmed successfully.");
    Ok(HttpResponse::Ok().finish())
}

/// Consumes a non-expired verification token and confirms the matching pending user.
///
/// Returns `true` if exactly one pending user was confirmed. Returns `false` if
/// the token is invalid, expired, already used, or the matching user is not
/// pending confirmation.
///
/// A valid non-expired token is consumed even if the matching user is not
/// pending confirmation.
#[tracing::instrument(name = "Confirming user registration is database", skip_all)]
async fn confirm_user_registration(
    hashed_token: &common::TokenHash,
    pg_pool: &PgPool,
) -> Result<bool, sqlx::Error> {
    let query_res = sqlx::query!(
        r#"
        WITH consumed_token AS (
            DELETE FROM user_email_verification_tokens
            WHERE token_hash = $1
            AND expires_at > now()
            RETURNING user_id
        )
        UPDATE users
        SET status = 'confirmed'
        FROM consumed_token
        WHERE users.id = consumed_token.user_id
        AND users.status = 'pending_confirmation'
        "#,
        hashed_token.as_bytes()
    )
    .execute(pg_pool)
    .await?;
    Ok(query_res.rows_affected() == 1)
}
