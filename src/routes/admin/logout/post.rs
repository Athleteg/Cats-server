use super::super::{dashboard::LOGOUT_CSRF_SCOPE, login::flash::LoginFlash};
use super::logout_error::LogoutError;
use crate::{
    authorisation,
    http::{csrf, flash},
    session::Session,
};
use actix_web::{HttpResponse, http, web};
use sqlx::PgPool;

#[derive(serde::Deserialize)]
pub(crate) struct LogoutForm {
    csrf_token: String,
}

#[tracing::instrument(name = "Logging out admin", skip_all, fields(admin_id = %admin.id()))]
pub(crate) async fn logout(
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    form: web::Form<LogoutForm>,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, LogoutError> {
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        LOGOUT_CSRF_SCOPE,
        &form.csrf_token,
    )?;

    sqlx::query!(
        r#"
        UPDATE admin_users
        SET session_epoch = CASE
            WHEN session_epoch = 2147483647 THEN 1
            ELSE session_epoch + 1
        END
        WHERE id = $1
        "#,
        admin.id()
    )
    .execute(pg_pool.as_ref())
    .await
    .map_err(LogoutError::Database)?;

    // `reset`, not `purge`: the flash below must be persisted (see Session::reset).
    session.reset();

    // The redirect target (login page) owns the message type.
    flash::set(&session, LoginFlash::LoggedOut);

    Ok(HttpResponse::SeeOther()
        .insert_header((http::header::LOCATION, "/admin/login"))
        .finish())
}
