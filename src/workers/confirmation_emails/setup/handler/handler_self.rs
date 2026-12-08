use super::super::queue::ConfirmationEmailJob;
use super::{handler_error::ConfirmationHandlerError, skip_reason::ConfirmationSkipReason};
use crate::{
    common, domain,
    email_client::{EmailClient, EmailSender},
    jobs::{ClaimedJob, HandleResult, JobHandler},
    models::application_base_url::ApplicationBaseUrl,
};
use sqlx::PgPool;
use std::sync::Arc;

pub(crate) const EMAIL_VERIFICATION_TTL_HOURS: u8 = 24;

pub(crate) struct ConfirmationEmailHandler {
    pg_pool: PgPool,
    email_client: Arc<EmailClient>,
    base_url: ApplicationBaseUrl,
}

impl ConfirmationEmailHandler {
    pub(crate) fn new(
        pg_pool: PgPool,
        email_client: Arc<EmailClient>,
        base_url: ApplicationBaseUrl,
    ) -> Self {
        Self {
            pg_pool,
            email_client,
            base_url,
        }
    }
}

impl ConfirmationEmailHandler {
    /// Best-effort: an unused hash is harmless (it expires and retention purges it),
    /// so a failure is logged, never propagated.
    async fn discard_unused_token(&self, token_hash: &common::TokenHash, job_id: i64) {
        let result = sqlx::query!(
            r#"
            DELETE
            FROM user_email_verification_tokens
            WHERE token_hash = $1
            "#,
            token_hash.as_bytes()
        )
        .execute(&self.pg_pool)
        .await;

        if let Err(error) = result {
            tracing::warn!(
                job_id,
                error = ?error,
                "failed to delete unused verification token hash; it will expire"
            );
        }
    }
}

impl JobHandler<ConfirmationEmailJob> for ConfirmationEmailHandler {
    type Success = ();
    type SkipReason = ConfirmationSkipReason;
    type Error = ConfirmationHandlerError;

    async fn handle(
        &self,
        claimed_job: &ClaimedJob<ConfirmationEmailJob>,
    ) -> Result<HandleResult<Self::Success, Self::SkipReason>, Self::Error> {
        let payload = sqlx::query!(
            r#"
            SELECT
                q.user_id,
                q.recipient_email,
                COALESCE(
                    u.status = 'pending_confirmation'
                    AND u.email::text = q.recipient_email,
                    FALSE
                ) AS "eligible!"
            FROM user_confirmation_emails AS q
            LEFT JOIN users AS u ON u.id = q.user_id
            WHERE q.id = $1
                AND q.status = 'processing'
                AND q.lease_token = $2
                AND q.lease_expires_at > now()
            "#,
            claimed_job.job().id,
            claimed_job.lease_token()
        )
        .fetch_optional(&self.pg_pool)
        .await
        .map_err(ConfirmationHandlerError::LoadPayload)?;

        let Some(payload) = payload else {
            return Ok(HandleResult::Abandoned);
        };

        let Some(raw_email) = payload.recipient_email else {
            return Ok(HandleResult::Skipped(ConfirmationSkipReason::EmailRedacted));
        };

        let (Some(user_id), true) = (payload.user_id, payload.eligible) else {
            return Ok(HandleResult::Skipped(
                ConfirmationSkipReason::UserIneligible,
            ));
        };

        let Ok(recipient_email) = domain::UserEmail::parse(&raw_email) else {
            return Ok(HandleResult::Skipped(ConfirmationSkipReason::InvalidEmail));
        };

        // Mint fresh bearer token in memory; persist ONLY its SHA-256 hash,
        // conditioned on the user still existing in `pending_confirmation`.
        let token = common::Token::generate(common::TokenLength::Chars25);
        let token_hash = token.hash_token();

        let inserted = sqlx::query!(
            r#"
            INSERT INTO user_email_verification_tokens (token_hash, user_id, expires_at)
            SELECT $1, u.id, now() + ($3::int * interval '1 hour')
            FROM users AS u
            WHERE u.id = $2
                AND u.status = 'pending_confirmation'
            "#,
            token_hash.as_bytes(),
            user_id,
            i32::from(EMAIL_VERIFICATION_TTL_HOURS)
        )
        .execute(&self.pg_pool)
        .await
        .map_err(ConfirmationHandlerError::StoreToken)?;

        if inserted.rows_affected() == 0 {
            return Ok(HandleResult::Skipped(
                ConfirmationSkipReason::UserIneligible,
            ));
        }

        let mut confirmation_link = self
            .base_url
            .as_url()
            .join("auth/register/confirm")
            .map_err(ConfirmationHandlerError::InvalidConfirmationUrl)?;
        confirmation_link
            .query_pairs_mut()
            .append_pair("registration_token", token.expose_to_str());

        let html_body = format!(
            "Welcome to CATS!<br />Click <a href=\"{confirmation_link}\">here</a> to confirm your profile."
        );
        let plain_body =
            format!("Welcome to CATS!\nVisit {confirmation_link} to confirm your profile.");

        if let Err(err) = self
            .email_client
            .send_email(
                &recipient_email,
                "Confirm your CATS account",
                &html_body,
                &plain_body,
            )
            .await
        {
            // Delete the hash only when the provider definitely refused the email (4xx).
            // On 5xx/timeouts the email may already be on its way; deleting the hash would
            // turn a delivered link into a dead one. Kept hashes expire after the token TTL.
            if err.is_definitely_not_accepted() {
                self.discard_unused_token(&token_hash, claimed_job.job().id)
                    .await;
            }
            return Err(ConfirmationHandlerError::EmailProvider(err));
        }

        Ok(HandleResult::Succeeded(()))
    }
}
