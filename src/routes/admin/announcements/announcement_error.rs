use super::domain::DraftValidationError;
use crate::{http, idempotency};
use thiserror::Error;

/// Error returned by the announcement publishing flow.
#[derive(Debug, Error)]
pub(crate) enum AnnouncementsError {
    #[error(transparent)]
    Idempotency(#[from] idempotency::IdempotencyRequestError),

    #[error(transparent)]
    Csrf(#[from] http::csrf::CsrfError),

    #[error(transparent)]
    InvalidDraft(#[from] DraftValidationError),

    #[error("expected version must be positive")]
    InvalidVersion,

    #[error("announcement was not found")]
    NotFound,

    #[error("published announcement cannot be changed")]
    Published,

    #[error("announcement was changed by another request; reload and retry")]
    StaleVersion,

    #[error("announcement edit version cannot be greater than 255")]
    VersionExhausted,

    /// An unexpected infrastructure failure occurred.
    #[error(transparent)]
    Internal(#[from] InternalAnnouncementsError),
}

#[derive(Debug, Error)]
#[error("internal error occurred")]
pub(crate) struct InternalAnnouncementsError(#[source] InternalAnnouncementsErrorRepr);

impl InternalAnnouncementsError {
    pub(super) fn database(source: sqlx::Error) -> Self {
        Self(InternalAnnouncementsErrorRepr::Database { source })
    }
}

#[derive(Debug, Error)]
enum InternalAnnouncementsErrorRepr {
    #[error("announcement database operation failed")]
    Database {
        #[source]
        source: sqlx::Error,
    },
}

impl actix_web::ResponseError for AnnouncementsError {
    fn status_code(&self) -> actix_web::http::StatusCode {
        use actix_web::http::StatusCode;
        match self {
            Self::Idempotency(source) => source.status_code(),
            Self::Csrf(_) => StatusCode::FORBIDDEN,
            Self::InvalidDraft(_) | Self::InvalidVersion => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Published | Self::StaleVersion | Self::VersionExhausted => StatusCode::CONFLICT,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> actix_web::HttpResponse<actix_web::body::BoxBody> {
        match self {
            Self::Idempotency(source) => source.error_response(),
            Self::Internal(err) => {
                tracing::error!(error = ?err, "internal announcement request failure");
                actix_web::HttpResponse::InternalServerError().finish()
            }
            _ => actix_web::HttpResponse::build(self.status_code()).finish(),
        }
    }
}
