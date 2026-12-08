use super::super::task::RetentionTask;
use sqlx::PgPool;
use std::time::Duration;

const TTL: Duration = Duration::from_secs(90 * 24 * 60 * 60);

pub(crate) struct AnnouncementDeliveries;

impl RetentionTask for AnnouncementDeliveries {
    const NAME: &'static str = "announcement_deliveries";
    // 90-day retention: daily is enough; the partial index keeps empty runs cheap.
    const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

    /// Terminal rows only; pending/processing rows are never selected.
    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            WITH doomed AS (
                SELECT id
                FROM admin_announcement_deliveries
                WHERE status IN ('sent', 'skipped', 'dead')
                    AND finished_at < now() - make_interval(secs => $1)
                ORDER BY finished_at, id
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            DELETE FROM admin_announcement_deliveries AS delivery
            USING doomed
            WHERE delivery.id = doomed.id
            "#,
            TTL.as_secs_f64(),
            limit
        )
        .execute(pool)
        .await?;
        Ok(res.rows_affected())
    }
}
