use super::super::announcement_error::{AnnouncementsError, InternalAnnouncementsError};
use super::super::domain;
use super::render;
use crate::{
    authorisation,
    http::{csrf, flash},
    session::Session,
};
use actix_web::{HttpResponse, http, web};
use sqlx::PgPool;

pub(crate) async fn list_announcements(
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let mut connection = pg_pool
        .acquire()
        .await
        .map_err(InternalAnnouncementsError::database)?;

    // Drafts are admin id related only.
    let draft_list = domain::list_drafts(&mut connection, admin.id())
        .await
        .map_err(InternalAnnouncementsError::database)?;

    // Published are from all admin ids.
    let published_list = domain::list_published(&mut connection)
        .await
        .map_err(InternalAnnouncementsError::database)?;

    Ok(HttpResponse::Ok()
        .content_type(http::header::ContentType::html())
        .body(render::list_page(
            &draft_list,
            &published_list,
            &flash::take_html::<domain::AnnouncementFlash>(&session),
            uuid::Uuid::new_v4().to_string(),
            csrf.issue(
                csrf::CsrfSubject::from_admin(&admin),
                domain::csrf_create_scope(),
            ),
        )))
}
