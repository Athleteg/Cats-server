use super::super::delivery_job::AnnouncementDeliveryJob;
use super::delivery_queue_error::AnnouncementDeliveryQueueError;
use crate::jobs::{ClaimedJob, DurableQueue};
use sqlx::PgPool;
use std::time::Duration;

pub(crate) struct AnnouncementDeliveryQueue {
    pg_pool: PgPool,
}

impl AnnouncementDeliveryQueue {
    pub(crate) fn new(pg_pool: PgPool) -> Self {
        Self { pg_pool }
    }
}

impl DurableQueue for AnnouncementDeliveryQueue {
    type Job = AnnouncementDeliveryJob;
    type Success = ();
    type Error = AnnouncementDeliveryQueueError;

    async fn claim(
        &self,
        limit: usize,
        lease_duration: Duration,
        max_attempts: u8,
    ) -> Result<Vec<ClaimedJob<Self::Job>>, Self::Error> {
        let limit =
            i64::try_from(limit).map_err(|_| AnnouncementDeliveryQueueError::NumericOutOfRange)?;
        let max_attempts = i16::from(max_attempts);

        let lease_token = uuid::Uuid::new_v4();
        let lease_duration_secs = lease_duration.as_secs_f64();

        let rows = sqlx::query!(
            r#"
            WITH candidates AS (
                SELECT id
                FROM admin_announcement_deliveries
                WHERE status = 'pending'
                    AND available_at <= now()
                    AND attempt_count < $1
                ORDER BY available_at, id
                FOR UPDATE SKIP LOCKED
                LIMIT $2
            )
            UPDATE admin_announcement_deliveries AS delivery
            SET
                status = 'processing',
                attempt_count = delivery.attempt_count + 1,
                lease_token = $3,
                lease_expires_at = now() + make_interval(secs => $4),
                updated_at = now()
            FROM candidates
            WHERE delivery.id = candidates.id
            RETURNING
                delivery.id,
                delivery.announcement_id,
                delivery.attempt_count,
                delivery.lease_token AS "lease_token!"
            "#,
            max_attempts,
            limit,
            lease_token,
            lease_duration_secs
        )
        .fetch_all(&self.pg_pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                let attempt = u8::try_from(row.attempt_count)
                    .map_err(|_| AnnouncementDeliveryQueueError::NumericOutOfRange)?;
                let jitter_seed = u64::try_from(row.id)
                    .map_err(|_| AnnouncementDeliveryQueueError::NumericOutOfRange)?;
                Ok(ClaimedJob::new(
                    AnnouncementDeliveryJob {
                        delivery_id: row.id,
                        announcement_id: row.announcement_id,
                    },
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
            UPDATE admin_announcement_deliveries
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
            claimed_job.job().delivery_id,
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
            UPDATE admin_announcement_deliveries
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
            claimed_job.job().delivery_id,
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
            UPDATE admin_announcement_deliveries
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
            claimed_job.job().delivery_id,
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
            UPDATE admin_announcement_deliveries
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
            claimed_job.job().delivery_id,
            claimed_job.lease_token(),
            error
        )
        .execute(&self.pg_pool)
        .await?;

        Ok(res.rows_affected() == 1)
    }

    async fn recover_expired(&self, limit: usize, max_attempts: u8) -> Result<u64, Self::Error> {
        let limit =
            i64::try_from(limit).map_err(|_| AnnouncementDeliveryQueueError::NumericOutOfRange)?;
        let max_attempts = i16::from(max_attempts);

        let res = sqlx::query!(
            r#"
            WITH expired AS (
                SELECT id
                FROM admin_announcement_deliveries
                WHERE status = 'processing'
                    AND lease_expires_at <= now()
                ORDER BY lease_expires_at, id
                FOR UPDATE SKIP LOCKED
                LIMIT $1
            )
            UPDATE admin_announcement_deliveries AS delivery
            SET
                status = CASE
                    WHEN delivery.attempt_count >= $2
                        THEN 'dead'
                    ELSE 'pending'
                END,

                available_at = now(),

                finished_at = CASE
                    WHEN delivery.attempt_count >= $2
                        THEN now()
                    ELSE NULL
                END,

                last_error = CASE
                    WHEN delivery.attempt_count >= $2
                        THEN 'worker lease expired after maximum attempts'
                    ELSE 
                        'worker lease expired; delivery rescheduled'
                END,

                lease_token = NULL,
                lease_expires_at = NULL,
                updated_at = now()
            FROM expired
            WHERE delivery.id = expired.id
            "#,
            limit,
            max_attempts
        )
        .execute(&self.pg_pool)
        .await?;

        // Pending rows whose attempts are already exhausted (e.g. MAX_ATTEMPTS lowered
        // in a deploy) never match `claim`. Without this they never finish and
        // retention never purges them.
        let exhausted = sqlx::query!(
            r#"
            WITH exhausted AS (
                SELECT id
                FROM admin_announcement_deliveries
                WHERE status = 'pending' AND attempt_count >= $2
                ORDER BY id
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE admin_announcement_deliveries AS d
            SET status = 'dead',
                finished_at = now(),
                last_error = 'attempts exhausted before claim',
                updated_at = now()
            FROM exhausted
            WHERE d.id = exhausted.id
            "#,
            limit,
            max_attempts
        )
        .execute(&self.pg_pool)
        .await?;

        Ok(res.rows_affected() + exhausted.rows_affected())
    }
}
