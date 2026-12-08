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

const DELETE_DRAFT_OPERATION_KEY: idempotency::OperationKey =
    idempotency::OperationKey::from_static("admin.delete_announcement_draft.v1");

#[derive(serde::Deserialize)]
pub(crate) struct DeleteDraftForm {
    expected_ver: u8,
    idempotency_key: String,
    csrf_token: String,
}

#[tracing::instrument(
    name = "Deleting announcement draft",
    skip_all,
    fields(
        admin_id = %admin.id(),
        announcement_id = tracing::field::Empty
    )
)]
pub(crate) async fn delete_draft(
    path: web::Path<AnnouncementPath>,
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    form: web::Form<DeleteDraftForm>,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let announcement_id = path.into_inner().into_announcement_id();
    let form = form.into_inner();

    tracing::Span::current().record("announcement_id", tracing::field::display(announcement_id));

    // CSRF check.
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        &domain::csrf_delete_scope(announcement_id),
        &form.csrf_token,
    )?;

    if form.expected_ver == 0 {
        return Err(AnnouncementsError::InvalidVersion);
    }

    // The client must reuse the same key when retrying the same operation.
    let idempotency_key = idempotency::IdempotencyKey::parse_key(form.idempotency_key)?;

    // Create request hash as a fingerprint. Changing the parts in future should increase operation version string.
    let request_hash = idempotency::RequestHash::from_parts([
        announcement_id.as_bytes(),
        form.expected_ver.to_be_bytes().as_slice(),
    ]);

    let response = idempotent_response::run_admin(
        &pg_pool,
        admin.id(),
        DELETE_DRAFT_OPERATION_KEY,
        idempotency_key,
        request_hash,
        async |connection| {
            match domain::delete_draft(
                connection,
                announcement_id,
                admin.id(),
                form.expected_ver.into(),
            )
            .await
            .map_err(InternalAnnouncementsError::database)?
            {
                domain::DeleteOutcome::Deleted => {
                    tracing::debug!("announcement draft deleted; pending commit");
                }
                domain::DeleteOutcome::NotFound => return Err(AnnouncementsError::NotFound),
                domain::DeleteOutcome::Published => return Err(AnnouncementsError::Published),
                domain::DeleteOutcome::Stale { current_ver } => {
                    tracing::info!(
                        expected_ver = form.expected_ver,
                        current_ver,
                        "stale announcement deletion rejected"
                    );
                    return Err(AnnouncementsError::StaleVersion);
                }
            }

            Ok(idempotency::SavedResponse::redirect_to_path(
                "/admin/announcements",
            )?)
        },
    )
    .await?;

    // Setting flash msg to session.
    flash::set(&session, AnnouncementFlash::DraftDeleted);

    Ok(response)
}
