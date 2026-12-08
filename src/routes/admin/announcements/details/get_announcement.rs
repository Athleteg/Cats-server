use super::super::announcement_error::{AnnouncementsError, InternalAnnouncementsError};
use super::super::domain;
use super::render;
use crate::{
    authorisation,
    http::{csrf, flash},
    models::AnnouncementPath,
    session::Session,
};
use actix_web::{HttpResponse, http, web};
use sqlx::PgPool;

pub(crate) async fn get_announcement(
    path: web::Path<AnnouncementPath>,
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let mut connection = pg_pool
        .acquire()
        .await
        .map_err(InternalAnnouncementsError::database)?;

    let announcement = domain::get(
        &mut connection,
        path.into_inner().into_announcement_id(),
        admin.id(),
    )
    .await
    .map_err(InternalAnnouncementsError::database)?
    .ok_or(AnnouncementsError::NotFound)?;

    Ok(HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(render::details_page(
            &announcement,
            &flash::take_html::<domain::AnnouncementFlash>(&session),
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
            uuid::Uuid::new_v4().to_string(),
            csrf.issue(
                csrf::CsrfSubject::from_admin(&admin),
                &domain::csrf_edit_scope(announcement.id),
            ),
            csrf.issue(
                csrf::CsrfSubject::from_admin(&admin),
                &domain::csrf_publish_scope(announcement.id),
            ),
            csrf.issue(
                csrf::CsrfSubject::from_admin(&admin),
                &domain::csrf_delete_scope(announcement.id),
            ),
        )))
}
