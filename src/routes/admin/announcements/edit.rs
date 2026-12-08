use super::{
    AnnouncementFlash,
    announcement_error::{AnnouncementsError, InternalAnnouncementsError},
    domain,
};
use crate::{
    authorisation,
    http::{csrf, flash, idempotent_response},
    idempotency,
    models::AnnouncementPath,
    session::Session,
};
use actix_web::{HttpResponse, web};
use sqlx::PgPool;

const EDIT_DRAFT_OPERATION_KEY: idempotency::OperationKey =
    idempotency::OperationKey::from_static("admin.edit_announcement_draft.v1");
#[derive(serde::Deserialize)]
pub(crate) struct EditDraftForm {
    title: String,
    text_content: String,
    html_content: String,
    // Since I have static server rendering for admin, I dont have control over headers browser will send me.
    expected_ver: u8,
    idempotency_key: String,
    csrf_token: String,
}

#[tracing::instrument(
    name = "Editing announcement draft", 
    skip_all,
    fields(
        admin_id = %admin.id(),
        announcement_id = tracing::field::Empty
    )
)]
pub(crate) async fn edit_draft(
    path: web::Path<AnnouncementPath>,
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    form: web::Form<EditDraftForm>,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let announcement_id = path.into_inner().into_announcement_id();
    let form = form.into_inner();

    tracing::Span::current().record("announcement_id", tracing::field::display(announcement_id));

    // CSRF check.
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        &domain::csrf_edit_scope(announcement_id),
        &form.csrf_token,
    )?;

    if form.expected_ver == 0 {
        return Err(AnnouncementsError::InvalidVersion);
    }

    let content = domain::DraftContent::parse(form.title, form.text_content, form.html_content)?;

    // The client must reuse the same key when retrying the same operation.
    let idempotency_key = idempotency::IdempotencyKey::parse_key(form.idempotency_key)?;

    // Create request hash as a fingerprint. Changing the parts in future should increase operation version string.
    let request_hash = idempotency::RequestHash::from_parts([
        announcement_id.as_bytes(),
        form.expected_ver.to_be_bytes().as_slice(),
        content.title().as_bytes(),
        content.text_content().as_bytes(),
        content.html_content().as_bytes(),
    ]);

    let response = idempotent_response::run_admin(
        &pg_pool,
        admin.id(),
        EDIT_DRAFT_OPERATION_KEY,
        idempotency_key,
        request_hash,
        async |connection| {
            match domain::edit_draft(
                connection,
                announcement_id,
                admin.id(),
                form.expected_ver.into(),
                &content,
            )
            .await
            .map_err(InternalAnnouncementsError::database)?
            {
                domain::EditOutcome::Updated { ver } => {
                    tracing::debug!(ver, "announcement draft has been updated");
                }
                domain::EditOutcome::NotFound => return Err(AnnouncementsError::NotFound),
                domain::EditOutcome::Published => return Err(AnnouncementsError::Published),
                domain::EditOutcome::VersionExhausted => {
                    return Err(AnnouncementsError::VersionExhausted);
                }
                domain::EditOutcome::Stale { current_ver } => {
                    tracing::info!(
                        expected_ver = form.expected_ver,
                        current_ver,
                        "stale announcement edit rejected"
                    );
                    return Err(AnnouncementsError::StaleVersion);
                }
            }

            Ok(idempotency::SavedResponse::redirect_to_path(&format!(
                "/admin/announcements/{announcement_id}"
            ))?)
        },
    )
    .await?;

    // Setting flash msg to session.
    flash::set(&session, AnnouncementFlash::DraftSaved);

    Ok(response)
}
