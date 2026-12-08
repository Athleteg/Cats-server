use super::super::task::RetentionTask;
use sqlx::PgPool;
use std::time::Duration;

/// Kept longer than the 24h verification token TTL so an unconfirmed user who
/// missed the initial link can re-submit registration (after cooldown) and
/// confirm without losing their reserved username/email immediately.
const TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Number of hours before a registration email verification token expires.
const EMAIL_VERIFICATION_TTL_HOURS: u8 = 24;

// The user must outlive their own token, or we'd delete a confirmable account.
const _: () = assert!(TTL.as_secs() > EMAIL_VERIFICATION_TTL_HOURS as u64 * 3600);

pub(crate) struct StalePendingUsers;

impl RetentionTask for StalePendingUsers {
    const NAME: &'static str = "stale_pending_users";
    const INTERVAL: Duration = Duration::from_secs(60 * 60);

    /// Purges never-confirmed accounts older than 7 days that have neither a
    /// live verification token nor an active (`pending`/`processing`) outbox job.
    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            WITH doomed AS (
                SELECT u.id
                FROM users AS u
                WHERE u.status = 'pending_confirmation'
                    AND u.created_at < now() - make_interval(secs => $1)
                    AND NOT EXISTS (
                        SELECT 1 FROM user_email_verification_tokens AS t
                        WHERE t.user_id = u.id
                            AND t.expires_at > now()
                    )
                    AND NOT EXISTS (
                        SELECT 1 FROM user_confirmation_emails AS e
                        WHERE e.user_id = u.id
                            AND e.status IN ('pending', 'processing')
                    )
                ORDER BY u.created_at
                LIMIT $2
                FOR UPDATE OF u SKIP LOCKED
            )
            DELETE FROM users AS u
            USING doomed AS d
            WHERE u.id = d.id
            "#,
            TTL.as_secs_f64(),
            limit
        )
        .execute(pool)
        .await?;

        Ok(res.rows_affected())
    }
}
