use super::queue_error::ConfirmationQueueError;
use crate::jobs::{ClaimedJob, DurableQueue};
use sqlx::PgPool;
use std::time::Duration;

#[derive(Debug)]
pub(crate) struct ConfirmationEmailJob {
    pub(crate) id: i64,
}

pub(crate) struct ConfirmationEmailQueue {
    pg_pool: PgPool,
}

impl ConfirmationEmailQueue {
    pub(crate) fn new(pg_pool: PgPool) -> Self {
        Self { pg_pool }
    }
}

impl DurableQueue for ConfirmationEmailQueue {
    type Job = ConfirmationEmailJob;
    type Success = ();
    type Error = ConfirmationQueueError;

    async fn claim(
        &self,
        limit: usize,
        lease_duration: Duration,
        max_attempts: u8,
    ) -> Result<Vec<ClaimedJob<Self::Job>>, Self::Error> {
        let limit = i64::try_from(limit).map_err(|_| ConfirmationQueueError::NumericOutOfRange)?;
        let max_attempts = i16::from(max_attempts);
        let lease_token = uuid::Uuid::new_v4();

        let rows = sqlx::query!(
            r#"
            WITH candidates AS (
                SELECT id
                FROM user_confirmation_emails
                WHERE status = 'pending'
                    AND available_at <= now()
                    AND attempt_count < $1
                ORDER BY available_at, id
                FOR UPDATE SKIP LOCKED
                LIMIT $2
            )
            UPDATE user_confirmation_emails AS q
            SET
                status = 'processing',
                attempt_count = q.attempt_count + 1,
                lease_token = $3,
                lease_expires_at = now() + make_interval(secs => $4),
                updated_at = now()
            FROM candidates
            WHERE q.id = candidates.id
            RETURNING
                q.id,
                q.attempt_count,
                q.lease_token AS "lease_token!"
            "#,
            max_attempts,
            limit,
            lease_token,
            lease_duration.as_secs_f64()
        )
        .fetch_all(&self.pg_pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                let attempt = u8::try_from(row.attempt_count)
                    .map_err(|_| ConfirmationQueueError::NumericOutOfRange)?;
                let jitter_seed =
                    u64::try_from(row.id).map_err(|_| ConfirmationQueueError::NumericOutOfRange)?;
                Ok(ClaimedJob::new(
                    ConfirmationEmailJob { id: row.id },
                    row.lease_token,
                    attempt,
                    jitter_seed,
                ))
            })
            .collect()
    }

    async fn mark_succeeded(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        _success: &Self::Success,
    ) -> Result<bool, Self::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_confirmation_emails
            SET
                status = 'sent',
                finished_at = now(),
                last_error = NULL,
                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            WHERE id = $1
                AND status = 'processing'
                AND lease_token = $2
                AND lease_expires_at > now()
            "#,
            claimed_job.job().id,
            claimed_job.lease_token()
        )
        .execute(&self.pg_pool)
        .await?;
        Ok(res.rows_affected() == 1)
    }

    async fn mark_skipped(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        reason: &str,
    ) -> Result<bool, Self::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_confirmation_emails
            SET
                status = 'skipped',
                finished_at = now(),
                last_error = $3,
                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            WHERE id = $1
                AND status = 'processing'
                AND lease_token = $2
                AND lease_expires_at > now()
            "#,
            claimed_job.job().id,
            claimed_job.lease_token(),
            reason
        )
        .execute(&self.pg_pool)
        .await?;
        Ok(res.rows_affected() == 1)
    }

    async fn reschedule(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        delay: Duration,
        error: &str,
    ) -> Result<bool, Self::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_confirmation_emails
            SET
                status = 'pending',
                available_at = now() + make_interval(secs => $3),
                last_error = $4,
                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            WHERE id = $1
                AND status = 'processing'
                AND lease_token = $2
                AND lease_expires_at > now()
            "#,
            claimed_job.job().id,
            claimed_job.lease_token(),
            delay.as_secs_f64(),
            error
        )
        .execute(&self.pg_pool)
        .await?;
        Ok(res.rows_affected() == 1)
    }

    async fn mark_dead(
        &self,
        claimed_job: &ClaimedJob<Self::Job>,
        error: &str,
    ) -> Result<bool, Self::Error> {
        let res = sqlx::query!(
            r#"
            UPDATE user_confirmation_emails
            SET
                status = 'dead',
                finished_at = now(),
                last_error = $3,
                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            WHERE id = $1
                AND status = 'processing'
                AND lease_token = $2
                AND lease_expires_at > now()
            "#,
            claimed_job.job().id,
            claimed_job.lease_token(),
            error
        )
        .execute(&self.pg_pool)
        .await?;
        Ok(res.rows_affected() == 1)
    }

    async fn recover_expired(&self, limit: usize, max_attempts: u8) -> Result<u64, Self::Error> {
        let limit = i64::try_from(limit).map_err(|_| ConfirmationQueueError::NumericOutOfRange)?;
        let max_attempts = i16::from(max_attempts);

        let res = sqlx::query!(
            r#"
            WITH expired AS (
                SELECT id
                FROM user_confirmation_emails
                WHERE status = 'processing'
                    AND lease_expires_at <= now()
                ORDER BY lease_expires_at, id
                FOR UPDATE SKIP LOCKED
                LIMIT $1
            )
            UPDATE user_confirmation_emails AS q
            SET
                status = CASE WHEN q.attempt_count >= $2 THEN 'dead' ELSE 'pending' END,
                available_at = now(),
                finished_at = CASE WHEN q.attempt_count >= $2 THEN now() ELSE NULL END,
                last_error = CASE
                    WHEN q.attempt_count >= $2 THEN 'worker lease expired after maximum attempts'
                    ELSE 'worker lease expired; confirmation email rescheduled'
                END,
                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            FROM expired
            WHERE q.id = expired.id
            "#,
            limit,
            max_attempts
        )
        .execute(&self.pg_pool)
        .await?;

        let exhausted = sqlx::query!(
            r#"
            WITH exhausted AS (
                SELECT id
                FROM user_confirmation_emails
                WHERE status = 'pending' AND attempt_count >= $2
                ORDER BY id
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE user_confirmation_emails AS q
            SET status = 'dead',
                finished_at = now(),
                last_error = 'attempts exhausted before claim',
                updated_at = now()
            FROM exhausted
            WHERE q.id = exhausted.id
            "#,
            limit,
            max_attempts
        )
        .execute(&self.pg_pool)
        .await?;

        Ok(res.rows_affected() + exhausted.rows_affected())
    }
}
