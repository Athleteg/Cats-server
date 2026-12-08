use super::super::task::RetentionTask;
use crate::http::csrf;
use sqlx::PgPool;
use std::time::Duration;

const TTL: Duration = Duration::from_secs(24 * 60 * 60);

// A form older than the CSRF TTL is rejected before idempotency is consulted,
// so records only need to outlive it. Enforced by the compiler.
const _: () = assert!(TTL.as_secs() > csrf::CSRF_TOKEN_TTL.as_secs());

pub(crate) struct AdminIdempotencyRecords;

impl RetentionTask for AdminIdempotencyRecords {
    const NAME: &'static str = "admin_idempotency_records";
    const INTERVAL: Duration = Duration::from_secs(60 * 60);

    async fn purge_batch(pool: &PgPool, limit: i64) -> Result<u64, sqlx::Error> {
        let res = sqlx::query!(
            r#"
            WITH doomed AS (
                SELECT admin_id, operation_key, idempotency_key
                FROM admin_idempotency_records
                WHERE created_at < now() - make_interval(secs => $1)
                ORDER BY created_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            DELETE FROM admin_idempotency_records AS r
            USING doomed AS d
            WHERE r.admin_id = d.admin_id
                AND r.operation_key = d.operation_key
                AND r.idempotency_key = d.idempotency_key
            "#,
            TTL.as_secs_f64(),
            limit
        )
        .execute(pool)
        .await?;

        Ok(res.rows_affected())
    }
}
