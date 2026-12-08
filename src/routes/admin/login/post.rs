use super::flash::LoginFlash;
use crate::{
    authentication,
    http::flash,
    session::{Session, SessionError},
};
use actix_web::{HttpResponse, ResponseError, http, web};
use secrecy::SecretString;
use sqlx::PgPool;
use thiserror::Error;

/// Only internal failures are errors. Invalid credentials are an expected outcome
/// handled in the handler (it needs the session to set the flash).
#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InternalLoginPostError(InternalLoginPostErrorRepr);

impl InternalLoginPostError {
    fn authentication(source: authentication::InternalAdminAuthenticationError) -> Self {
        Self(InternalLoginPostErrorRepr::Authentication { source })
    }

    fn session(source: SessionError) -> Self {
        Self(InternalLoginPostErrorRepr::Session { source })
    }
}

#[derive(Debug, Error)]
enum InternalLoginPostErrorRepr {
    #[error("admin authentication failed internally")]
    Authentication {
        #[source]
        source: authentication::InternalAdminAuthenticationError,
    },

    #[error("failed to establish admin session")]
    Session {
        #[source]
        source: SessionError,
    },
}

impl ResponseError for InternalLoginPostError {
    // Empty body: no internal detail leaks. TracingLogger records the attached error.
    fn error_response(&self) -> HttpResponse {
        HttpResponse::InternalServerError().finish()
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct LoginForm {
    username: String,
    password: SecretString,
}

#[tracing::instrument(name = "Logging in", skip_all, fields(admin_id = tracing::field::Empty))]
pub(crate) async fn login(
    session: Session,
    login_form: web::Form<LoginForm>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, InternalLoginPostError> {
    let form = login_form.into_inner();
    let creds = authentication::Credentials::new(&form.username, form.password);

    let (admin_id, session_epoch) = match authentication::authenticate_admin(creds, &pg_pool).await
    {
        Ok(found) => found,
        Err(authentication::AdminAuthenticationError::InvalidCredentials) => {
            flash::set(&session, LoginFlash::InvalidCredentials);
            return Ok(see_other("/admin/login"));
        }
        Err(authentication::AdminAuthenticationError::Overloaded) => {
            return Ok(HttpResponse::ServiceUnavailable()
                .insert_header((http::header::RETRY_AFTER, "2"))
                .finish());
        }
        Err(authentication::AdminAuthenticationError::Internal(source)) => {
            return Err(InternalLoginPostError::authentication(source));
        }
    };

    // Clears pre-login state, including any pending flash: intended.
    session
        .establish_admin(admin_id, session_epoch)
        .map_err(InternalLoginPostError::session)?;

    tracing::Span::current().record("admin_id", tracing::field::display(&admin_id));

    Ok(see_other("/admin/dashboard"))
}

fn see_other(location: &'static str) -> HttpResponse {
    HttpResponse::SeeOther()
        .insert_header((http::header::LOCATION, location))
        .finish()
}
