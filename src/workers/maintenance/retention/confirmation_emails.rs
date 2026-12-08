use super::super::task::RetentionTask;
use sqlx::PgPool;
use std::time::Duration;

const TTL: Duration = Duration::from_secs(90 * 24 * 60 * 60);

pub(crate) struct ConfirmationEmails;

impl RetentionTask for ConfirmationEmails {
    const NAME: &'static str = "user_confirmation_emails";
    const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

    /// Terminal rows only; pending/processing rows remain part of the active outbox.
    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            WITH doomed AS (
                SELECT id
                FROM user_confirmation_emails
                WHERE status IN ('sent', 'skipped', 'dead')
                    AND finished_at < now() - make_interval(secs => $1)
                ORDER BY finished_at, id
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            DELETE FROM user_confirmation_emails AS q
            USING doomed
            WHERE q.id = doomed.id
            "#,
            TTL.as_secs_f64(),
            limit
        )
        .execute(pool)
        .await?;

        Ok(res.rows_affected())
    }
}
