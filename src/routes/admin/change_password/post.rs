use super::{
    change_password_error::{
        ChangeAdminPasswordHttpError, InternalChangeAdminPasswordError, PasswordChangeRejection,
    },
    flash::PasswordFlash,
};
use crate::{
    authentication, authorisation, domain,
    http::{csrf, flash},
    session,
};
use actix_web::{HttpResponse, http, web};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;

#[derive(serde::Deserialize)]
pub(crate) struct ChangePasswordForm {
    current_password: SecretString,
    new_password: SecretString,
    repeat_new_password: SecretString,
    csrf_token: String,
}

#[tracing::instrument(name = "Changing admin password", skip_all, fields(admin_id = %admin.id()))]
pub(crate) async fn change_password(
    form: web::Form<ChangePasswordForm>,
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: session::Session,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, ChangeAdminPasswordHttpError> {
    // Before any Argon2 work: a forged request must not cost CPU.
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        super::CSRF_SCOPE,
        &form.csrf_token,
    )?;

    let flash_message =
        match try_change_password(&session, &admin, form.into_inner(), &pg_pool).await? {
            Ok(()) => PasswordFlash::Changed,
            Err(rejection) => rejection.into_flash(),
        };

    // Must run AFTER establish_admin (which clears session state).
    flash::set(&session, flash_message);

    Ok(HttpResponse::SeeOther()
        .insert_header((http::header::LOCATION, "/admin/password"))
        .finish())
}

async fn try_change_password(
    session: &session::Session,
    admin: &authorisation::AuthorisedAdmin,
    form: ChangePasswordForm,
    pg_pool: &PgPool,
) -> Result<Result<(), PasswordChangeRejection>, ChangeAdminPasswordHttpError> {
    if form.new_password.expose_secret() != form.repeat_new_password.expose_secret() {
        return Ok(Err(PasswordChangeRejection::InputPasswordsNotMatch));
    }

    let new_password = match domain::UserNewPassword::parse(form.new_password) {
        Ok(pw) => pw,
        Err(err) => return Ok(Err(PasswordChangeRejection::NewPasswordValidation(err))),
    };

    let new_session_epoch = match authentication::change_admin_password(
        admin.id(),
        admin.session_epoch(),
        form.current_password,
        new_password.into_secret(),
        pg_pool,
    )
    .await
    {
        Ok(epoch) => epoch,
        Err(authentication::AdminPasswordChangeError::InvalidCurrentPassword) => {
            return Ok(Err(PasswordChangeRejection::CurrentPasswordIncorrect));
        }
        Err(authentication::AdminPasswordChangeError::PasswordChangeConflict) => {
            return Ok(Err(PasswordChangeRejection::PasswordChangeConflict));
        }
        Err(authentication::AdminPasswordChangeError::Overloaded) => {
            return Err(ChangeAdminPasswordHttpError::Overloaded);
        }
        Err(authentication::AdminPasswordChangeError::Internal(source)) => {
            return Err(InternalChangeAdminPasswordError::password_change(source).into());
        }
    };

    session
        .establish_admin(admin.id(), new_session_epoch)
        .map_err(InternalChangeAdminPasswordError::session)?;

    Ok(Ok(()))
}
