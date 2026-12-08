use super::super::task::RetentionTask;
use sqlx::PgPool;
use std::time::Duration;

pub(crate) struct EmailVerificationTokens;

impl RetentionTask for EmailVerificationTokens {
    const NAME: &'static str = "email_verification_tokens";
    const INTERVAL: Duration = Duration::from_secs(60 * 60);

    /// Expired tokens are unusable: confirmation requires `expires_at > now()`.
    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            WITH doomed AS (
                SELECT token_hash
                FROM user_email_verification_tokens
                WHERE expires_at < now()
                ORDER BY expires_at
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            DELETE FROM user_email_verification_tokens AS t
            USING doomed AS d
            WHERE t.token_hash = d.token_hash
            "#,
            limit
        )
        .execute(pool)
        .await?;
        Ok(res.rows_affected())
    }
}
