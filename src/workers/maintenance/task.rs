use sqlx::PgPool;
use std::time::Duration;

/// One time-based purge of one table.
///
/// Contract:
/// - delete at most `limit` rows per call (bounded locks and WAL);
/// - idempotent and safe under concurrent runners (`FOR UPDATE SKIP LOCKED`);
/// - SQL only. External I/O (S3, HTTP) is a business workflow → `jobs` queue.
pub(super) trait RetentionTask {
    /// Stable identifier for logs/metrics.
    const NAME: &'static str;
    /// Delay between runs once the backlog is drained.
    const INTERVAL: Duration;
    const BATCH_SIZE: u32 = 1_000;

    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error>;
}
