use super::flash::PasswordFlash;
use crate::{authentication, domain, http, session};
use actix_web::{HttpResponse, http::StatusCode, http::header};
use thiserror::Error;

const OVERLOAD_RETRY_AFTER_SECS: &str = "2";

/// User-correctable rejections rendered via PRG flash on `GET /admin/password`.
pub(super) enum PasswordChangeRejection {
    InputPasswordsNotMatch,
    NewPasswordValidation(domain::NewPasswordParseError),
    CurrentPasswordIncorrect,
    PasswordChangeConflict,
}

impl PasswordChangeRejection {
    pub(super) fn into_flash(self) -> PasswordFlash {
        match self {
            Self::InputPasswordsNotMatch => PasswordFlash::NewPasswordsMismatch,
            Self::NewPasswordValidation(err) => PasswordFlash::NewPasswordInvalid(err),
            Self::CurrentPasswordIncorrect => PasswordFlash::CurrentPasswordIncorrect,
            Self::PasswordChangeConflict => PasswordFlash::ChangeConflict,
        }
    }
}

/// Non-redirect HTTP failures for `POST /admin/password`.
#[derive(Debug, Error)]
pub(crate) enum ChangeAdminPasswordHttpError {
    #[error(transparent)]
    Csrf(#[from] http::csrf::CsrfError),

    #[error("password change temporarily unavailable due to server load")]
    Overloaded,

    #[error(transparent)]
    Internal(#[from] InternalChangeAdminPasswordError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(crate) struct InternalChangeAdminPasswordError(#[from] InternalChangeAdminPasswordErrorRepr);

impl InternalChangeAdminPasswordError {
    pub(super) fn session(source: session::SessionError) -> Self {
        Self(InternalChangeAdminPasswordErrorRepr::Session { source })
    }

    pub(super) fn password_change(
        source: authentication::InternalAdminPasswordChangeError,
    ) -> Self {
        Self(InternalChangeAdminPasswordErrorRepr::PasswordChange { source })
    }
}

#[derive(Debug, Error)]
enum InternalChangeAdminPasswordErrorRepr {
    #[error("failed to re-establish admin session after password change")]
    Session {
        #[source]
        source: session::SessionError,
    },

    #[error("admin password change failed internally")]
    PasswordChange {
        #[source]
        source: authentication::InternalAdminPasswordChangeError,
    },
}

impl actix_web::ResponseError for ChangeAdminPasswordHttpError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::Csrf(_) => StatusCode::FORBIDDEN,
            Self::Overloaded => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        match self {
            Self::Csrf(_) => HttpResponse::Forbidden().finish(),
            Self::Overloaded => HttpResponse::ServiceUnavailable()
                .insert_header((header::RETRY_AFTER, OVERLOAD_RETRY_AFTER_SECS))
                .finish(),
            Self::Internal(err) => {
                tracing::error!(error = ?err, "internal admin password change failure");
                HttpResponse::InternalServerError().finish()
            }
        }
    }
}
