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

const PUBLISH_DRAFT_OPERATION_KEY: idempotency::OperationKey =
    idempotency::OperationKey::from_static("admin.publish_announcement_draft.v1");

#[derive(serde::Deserialize)]
pub(crate) struct PublishDraftForm {
    expected_ver: u8,
    idempotency_key: String,
    csrf_token: String,
}

#[tracing::instrument(
    name = "Publishing announcement from admin",
    skip_all,
    fields(
        admin_id = %admin.id(),
        announcement_id = tracing::field::Empty
    )
)]
pub(crate) async fn publish_draft(
    path: web::Path<AnnouncementPath>,
    admin: web::ReqData<authorisation::AuthorisedAdmin>,
    session: Session,
    form: web::Form<PublishDraftForm>,
    csrf: web::Data<csrf::Csrf>,
    pg_pool: web::Data<PgPool>,
) -> Result<HttpResponse, AnnouncementsError> {
    let announcement_id = path.into_inner().into_announcement_id();
    let form = form.into_inner();

    tracing::Span::current().record("announcement_id", tracing::field::display(announcement_id));

    // CSRF check.
    csrf.verify(
        csrf::CsrfSubject::from_admin(&admin),
        &domain::csrf_publish_scope(announcement_id),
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
        PUBLISH_DRAFT_OPERATION_KEY,
        idempotency_key,
        request_hash,
        async |connection| {
            match domain::publish_draft(
                connection,
                announcement_id,
                admin.id(),
                form.expected_ver.into(),
            )
            .await
            .map_err(InternalAnnouncementsError::database)?
            {
                domain::PublishOutcome::Published { queued_recipients } => {
                    tracing::info!(
                        queued_recipients,
                        "announcement publication prepared; pending commit"
                    );
                }
                // Domain-idempotent success, even with a different HTTP idempotency key.
                domain::PublishOutcome::AlreadyPublished => {
                    tracing::info!("announcement was already published");
                }
                domain::PublishOutcome::NotFound => return Err(AnnouncementsError::NotFound),
                domain::PublishOutcome::Stale { current_ver } => {
                    tracing::info!(
                        expected_ver = form.expected_ver,
                        current_ver,
                        "stale announcement publication rejected"
                    );
                    return Err(AnnouncementsError::StaleVersion);
                }
            }

            // published_at, all delivery rows and the idempotency record commit atomically.
            Ok(idempotency::SavedResponse::redirect_to_path(&format!(
                "/admin/announcements/{announcement_id}"
            ))?)
        },
    )
    .await?;

    // Setting flash msg to session.
    flash::set(&session, AnnouncementFlash::AnnouncementPublished);

    Ok(response)
}
