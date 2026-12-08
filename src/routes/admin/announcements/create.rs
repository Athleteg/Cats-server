use super::{
    AnnouncementFlash,
    announcement_error::{AnnouncementsError, InternalAnnouncementsError},
    domain,
};
use crate::{
    authorisation,
    http::{csrf, flash, idempotent_response},
    idempotency,
    session::Session,
};
use actix_web::{HttpResponse, web};
use sqlx::PgPool;

const CREATE_DRAFT_OPERATION_KEY: idempotency::OperationKey =
    idempotency::OperationKey::from_static("admin.create_announcement_draft.v1");

#[derive(serde::Deserialize)]
pub(crate) struct CreateDraftForm {
    title: String,
    text_content: String,
    html_content: String,
    // Since I have static server rendering for admin, I dont have control over headers browser will send me.
    idempotency_key: String,
    csrf_token: String,
}

#[tracing::instrument(
    name = "Creating announcement draft",
    skip_all,
    fields(
        admin_id = %admin.id(),
        announcement_id = tracing::field::Empty
    )
)]
pub(crate) async fn create_draft(
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    form: web::Form<CreateDraftForm>,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let form = form.into_inner();

    // CSRF check.
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        domain::csrf_create_scope(),
        &form.csrf_token,
    )?;

    let content = domain::DraftContent::parse(form.title, form.text_content, form.html_content)?;

    // The client must reuse the same key when retrying the same operation.
    let idempotency_key = idempotency::IdempotencyKey::parse_key(form.idempotency_key)?;

    // Create request hash as a fingerprint. Changing the parts in future should increase operation version string.
    let request_hash = idempotency::RequestHash::from_parts([
        content.title().as_bytes(),
        content.text_content().as_bytes(),
        content.html_content().as_bytes(),
    ]);

    let response = idempotent_response::run_admin::<AnnouncementsError, _>(
        &pg_pool,
        admin.id(),
        CREATE_DRAFT_OPERATION_KEY,
        idempotency_key,
        request_hash,
        async |connection| {
            let announcement_id = domain::create_draft(connection, admin.id(), &content)
                .await
                .map_err(InternalAnnouncementsError::database)?;

            // Attached to the span, so run_admin's post-commit event carries it.
            tracing::Span::current()
                .record("announcement_id", tracing::field::display(announcement_id));
            tracing::debug!("announcement draft inserted; pending commit");

            Ok(idempotency::SavedResponse::redirect_to_path(&format!(
                "/admin/announcements/{announcement_id}"
            ))?)
        },
    )
    .await?;

    // Setting flash msg to session.
    flash::set(&session, AnnouncementFlash::DraftCreated);

    Ok(response)
}
