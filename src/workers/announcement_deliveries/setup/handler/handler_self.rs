use super::super::delivery_job::AnnouncementDeliveryJob;
use super::{handler_error::AnnouncementHandlerError, skip_reason::AnnouncementHandlerSkipReason};
use crate::{
    domain,
    email_client::{EmailClient, EmailSender},
    jobs::{ClaimedJob, HandleResult, JobHandler},
};
use sqlx::PgPool;
use std::sync::Arc;

pub(crate) struct AnnouncementDeliveryHandler {
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
}

impl AnnouncementDeliveryHandler {
    pub(crate) fn new(pg_pool: PgPool, email_client: Arc<EmailClient>) -> Self {
        Self {
            pg_pool,
            email_client,
        }
    }
}

impl JobHandler<AnnouncementDeliveryJob> for AnnouncementDeliveryHandler {
    type Success = ();
    type SkipReason = AnnouncementHandlerSkipReason;
    type Error = AnnouncementHandlerError;

    async fn handle(
        &self,
        claimed_job: &ClaimedJob<AnnouncementDeliveryJob>,
    ) -> Result<HandleResult<Self::Success, Self::SkipReason>, Self::Error> {
        // Keep this predicate synchronized with the fan-out query.
        let payload = sqlx::query!(
            r#"
            SELECT
                delivery.recipient_email,
                announcement.title,
                announcement.text_content,
                announcement.html_content,
                COALESCE(
                    recipient.status = 'confirmed'
                    AND recipient.email::text = delivery.recipient_email,
                    FALSE
                ) AS "recipient_is_eligible!"
            FROM admin_announcement_deliveries AS delivery
            JOIN admin_announcements AS announcement
                ON announcement.id = delivery.announcement_id
            LEFT JOIN users AS recipient
                ON recipient.id = delivery.recipient_user_id
            WHERE delivery.id = $1
                AND delivery.status = 'processing'
                AND delivery.lease_token = $2
                AND delivery.lease_expires_at > now()
                AND announcement.published_at IS NOT NULL
            "#,
            claimed_job.job().delivery_id,
            claimed_job.lease_token()
        )
        .fetch_optional(&self.pg_pool)
        .await
        .map_err(AnnouncementHandlerError::LoadPayload)?;

        let Some(payload) = payload else {
            return Ok(HandleResult::Abandoned);
        };

        let Some(email) = payload.recipient_email else {
            return Ok(HandleResult::Skipped(
                AnnouncementHandlerSkipReason::EmailRedacted,
            ));
        };

        if !payload.recipient_is_eligible {
            return Ok(HandleResult::Skipped(
                AnnouncementHandlerSkipReason::RecipientIneligible,
            ));
        }

        let recipient_email = match domain::UserEmail::parse(&email) {
            Ok(recipient_email) => recipient_email,
            Err(error) => {
                tracing::warn!(
                    delivery_id = claimed_job.job().delivery_id,
                    announcement_id = %claimed_job.job().announcement_id,
                    error = ?error,
                    "confirmed user has an invalid email address; skipping email"
                );

                return Ok(HandleResult::Skipped(
                    AnnouncementHandlerSkipReason::InvalidEmail,
                ));
            }
        };

        self.email_client
            .send_email(
                &recipient_email,
                &payload.title,
                &payload.html_content,
                &payload.text_content,
            )
            .await
            .map_err(AnnouncementHandlerError::EmailProvider)?;

        Ok(HandleResult::Succeeded(()))
    }
}
