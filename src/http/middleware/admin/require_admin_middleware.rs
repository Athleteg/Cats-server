use super::require_admin_error::{InternalRequireAdminError, RequireAdminError};
use crate::{authorisation, session};
use actix_web::{
    HttpMessage, ResponseError,
    body::MessageBody,
    cookie,
    dev::{ServiceRequest, ServiceResponse},
    middleware::Next,
    web,
};
use sqlx::PgPool;

/// Requires an authenticated, non-revoked admin session.
///
/// # Why errors are returned as `Ok(response)`, never `Err`
///
/// Outer middleware only processes `Ok` responses. `DefaultHeaders` awaits the
/// inner service with `?`, so an `Err` skips CSP, `Cache-Control: no-store`
/// and `nosniff`. `SessionMiddleware` also skips `Err`, so `purge()` would never
/// send the cookie-removal header. Converting to a response here keeps every
/// admin response, including redirects and errors, behind the same headers.
pub(crate) async fn require_admin_middleware(
    req: ServiceRequest,
    next: Next<impl MessageBody + 'static>,
) -> Result<ServiceResponse<impl MessageBody>, actix_web::Error> {
    // Bound before matching: the `&req` borrow ends here, so every arm below
    // is free to move `req`.
    let authorisation = authorise(&req).await;

    match authorisation {
        Ok(admin) => {
            req.extensions_mut().insert(admin);
            next.call(req)
                .await
                .map(ServiceResponse::map_into_left_body)
        }
        Err(err @ RequireAdminError::Internal(_)) => {
            // `error_response` attaches the error to the response, so
            // TracingLogger records it (source chain included) as an error.
            Ok(req.error_response(err).map_into_right_body())
        }
        Err(err) => {
            // Expected outcomes (login required, access denied): not logged as
            // errors, so unauthenticated traffic doesn't flood the error logs.
            let response = err.error_response();
            Ok(req.into_response(response).map_into_right_body())
        }
    }
}

async fn authorise(
    req: &ServiceRequest,
) -> Result<authorisation::AuthorisedAdmin, RequireAdminError> {
    // 1. Database pool.
    let pg_pool = req
        .app_data::<web::Data<PgPool>>()
        .ok_or_else(InternalRequireAdminError::missing_pg_pool)?;

    // 2. Session.
    let session = session::Session::from_http_request(req.request());

    // 3. Session authentication.
    let principal = match session.principal() {
        Ok(principal) => principal,
        Err(err) => {
            // Typical cause: the session format changed (for example a new field
            // in AdminPrincipal) and old cookies no longer deserialize. Purge so
            // the browser drops the cookie instead of failing on every request.
            tracing::warn!(error = ?err, "unreadable admin session; login required");
            session.purge();
            return Err(RequireAdminError::LoginRequired);
        }
    };

    // Any non-admin principal (for example a future `User`) is treated as
    // "not logged in as admin".
    let Some(session::SessionPrincipal::Admin(admin)) = principal else {
        return Err(RequireAdminError::LoginRequired);
    };

    if admin.is_expired(cookie::time::OffsetDateTime::now_utc().unix_timestamp()) {
        session.purge();
        return Err(RequireAdminError::LoginRequired);
    }

    // 4. Admin authorisation against the database (epoch-based revocation).
    authorisation::require_admin_access(admin.admin_id(), admin.session_epoch(), pg_pool)
        .await
        .map_err(|err| match err {
            authorisation::AuthorisationError::UserNotExist => {
                // The admin was deleted: the cookie is useless, so drop it.
                // 404 intentionally hides that the admin area exists.
                session.purge();
                RequireAdminError::AdminAccessDenied
            }
            authorisation::AuthorisationError::SessionRevoked => {
                // Password changed elsewhere (epoch bumped): force a new login.
                session.purge();
                RequireAdminError::LoginRequired
            }
            other @ authorisation::AuthorisationError::Internal(_) => {
                InternalRequireAdminError::authorisation(other).into()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{middleware::session_middleware, security_headers};
    use actix_web::{App, HttpResponse, cookie::Key, http::header, middleware::from_fn, test};

    /// Regression test: the rejection must still pass through DefaultHeaders.
    #[actix_web::test]
    async fn unauthenticated_redirect_carries_security_headers() {
        // Lazy pool: never connects, because the request has no session and is
        // rejected before any database access.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/unused")
            .expect("lazy pool");
        let key = Key::from(&[7u8; 64][..]);

        let app = test::init_service(
            App::new()
                .wrap(security_headers::baseline())
                .wrap(session_middleware(&key))
                .app_data(web::Data::new(pool))
                .service(
                    web::scope("/admin")
                        .wrap(security_headers::admin())
                        .service(
                            web::scope("")
                                .wrap(from_fn(require_admin_middleware))
                                .route(
                                    "/dashboard",
                                    web::get().to(|| async { HttpResponse::Ok().finish() }),
                                ),
                        ),
                ),
        )
        .await;

        let res = test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/admin/dashboard")
                .to_request(),
        )
        .await;

        assert_eq!(res.status(), actix_web::http::StatusCode::SEE_OTHER);
        let h = res.headers();
        assert_eq!(h.get(header::LOCATION).unwrap(), "/admin/login");
        assert_eq!(h.get(header::CACHE_CONTROL).unwrap(), "no-store");
        assert!(
            h.get(header::CONTENT_SECURITY_POLICY)
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("default-src 'none'"),
            "admin CSP must win over baseline"
        );
        assert_eq!(h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    }
}
