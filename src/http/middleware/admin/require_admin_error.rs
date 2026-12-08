use crate::authorisation;
use actix_web::{HttpResponse, http};
use thiserror::Error;

#[derive(Debug, Error)]
pub(super) enum RequireAdminError {
    #[error("admin login is required")]
    LoginRequired,

    #[error("admin access denied")]
    AdminAccessDenied,

    #[error("internal admin access failure")]
    Internal(#[from] InternalRequireAdminError),
}

#[derive(Debug, Error)]
#[error(transparent)]
pub(super) struct InternalRequireAdminError(#[from] InternalRequireAdminErrorRepr);

impl InternalRequireAdminError {
    pub(super) fn authorisation(source: authorisation::AuthorisationError) -> Self {
        Self(InternalRequireAdminErrorRepr::Authorisation { source })
    }

    pub(super) fn missing_pg_pool() -> Self {
        Self(InternalRequireAdminErrorRepr::MissingPgPool)
    }
}

#[derive(Debug, Error)]
enum InternalRequireAdminErrorRepr {
    #[error("admin authorisation check failed internally")]
    Authorisation {
        #[source]
        source: authorisation::AuthorisationError,
    },

    #[error("PostgreSQL pool is missing from app data")]
    MissingPgPool,
}

impl actix_web::ResponseError for RequireAdminError {
    fn error_response(&self) -> actix_web::HttpResponse<actix_web::body::BoxBody> {
        match self {
            RequireAdminError::LoginRequired => HttpResponse::SeeOther()
                .insert_header((http::header::LOCATION, "/admin/login"))
                .finish(),
            // Intentionally hide that the admin area exists.
            RequireAdminError::AdminAccessDenied => HttpResponse::NotFound().finish(),
            RequireAdminError::Internal(_) => HttpResponse::InternalServerError().finish(),
        }
    }
}
