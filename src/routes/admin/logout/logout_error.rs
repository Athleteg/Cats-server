use crate::http::csrf;
use actix_web::{HttpResponse, ResponseError, http};
use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum LogoutError {
    #[error(transparent)]
    Csrf(#[from] csrf::CsrfError),

    #[error("failed to bump admin session epoch on logout")]
    Database(#[source] sqlx::Error),
}

impl ResponseError for LogoutError {
    fn status_code(&self) -> http::StatusCode {
        match self {
            Self::Csrf(_) => http::StatusCode::FORBIDDEN,
            Self::Database(_) => http::StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        if let Self::Database(err) = self {
            tracing::error!(error = ?err, "failed to revoke admin session epoch on logout");
        }
        HttpResponse::build(self.status_code()).finish()
    }
}
