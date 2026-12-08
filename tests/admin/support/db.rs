//! Assertions on admin-owned tables. Static (compile-time checked) queries only.
//! After changing any query here: `cargo sqlx prepare --workspace -- --all-targets`.
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;

pub(crate) struct Delivery {
    pub(crate) status: String,
    pub(crate) attempt_count: i16,
    pub(crate) recipient_email: Option<String>,
    pub(crate) recipient_user_id: Option<uuid::Uuid>,
    pub(crate) last_error: Option<String>,
}

pub(crate) struct Announcement {
    pub(crate) title: String,
    pub(crate) ver: i32,
}

pub(crate) async fn announcement(pool: &PgPool, id: uuid::Uuid) -> Announcement {
    sqlx::query_as!(
        Announcement,
        r#"
        SELECT title, ver::int4 AS "ver!"
        FROM admin_announcements
        WHERE id = $1
        "#,
        id
    )
    .fetch_one(pool)
    .await
    .expect("failed to load announcement")
}

/// Stands in for N earlier failed attempts, without running the worker N times.
pub(crate) async fn set_attempt_count(pool: &PgPool, announcement_id: uuid::Uuid, attempts: i16) {
    sqlx::query!(
        r#"
        UPDATE admin_announcement_deliveries
        SET attempt_count = $2
        WHERE announcement_id = $1
        "#,
        announcement_id,
        attempts
    )
    .execute(pool)
    .await
    .expect("failed to set attempt_count");
}

pub(crate) async fn deliveries(pool: &PgPool, announcement_id: uuid::Uuid) -> Vec<Delivery> {
    sqlx::query_as!(
        Delivery,
        r#"
        SELECT status, attempt_count, recipient_email, recipient_user_id, last_error
        FROM admin_announcement_deliveries
        WHERE announcement_id = $1
        ORDER BY id
        "#,
        announcement_id
    )
    .fetch_all(pool)
    .await
    .expect("failed to load deliveries")
}

pub(crate) async fn delivery_counts(
    pool: &PgPool,
    announcement_id: uuid::Uuid,
) -> HashMap<String, i64> {
    sqlx::query!(
        r#"
        SELECT status, count(*) AS "count!"
        FROM admin_announcement_deliveries
        WHERE announcement_id = $1
        GROUP BY status
        "#,
        announcement_id
    )
    .fetch_all(pool)
    .await
    .expect("failed to count deliveries")
    .into_iter()
    .map(|row| (row.status, row.count))
    .collect()
}

pub(crate) async fn announcement_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM admin_announcements"#)
        .fetch_one(pool)
        .await
        .expect("failed to count announcements")
}

/// Skips the retry back-off of THIS announcement's deliveries instead of sleeping through it.
pub(crate) async fn make_pending_deliveries_available(pool: &PgPool, announcement_id: uuid::Uuid) {
    sqlx::query!(
        r#"
        UPDATE admin_announcement_deliveries
        SET available_at = now()
        WHERE announcement_id = $1
            AND status = 'pending'
        "#,
        announcement_id
    )
    .execute(pool)
    .await
    .expect("failed to reset available_at");
}

/// Holds the row lock until `connection`'s transaction ends.
pub(crate) async fn lock_announcement_row(connection: &mut PgConnection, id: uuid::Uuid) {
    sqlx::query_scalar!(
        r#"
        SELECT id
        FROM admin_announcements
        WHERE id = $1
        FOR UPDATE
        "#,
        id
    )
    .fetch_one(connection)
    .await
    .expect("failed to lock announcement row");
}

/// PID of the session behind `connection` (e.g. a test transaction holding a lock).
pub(crate) async fn backend_pid(connection: &mut PgConnection) -> i32 {
    sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(connection)
        .await
        .expect("failed to read backend pid")
}

/// True while some session in this database waits on a lock held by `blocker_pid`.
pub(crate) async fn is_blocking_others(pool: &PgPool, blocker_pid: i32) -> bool {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM pg_stat_activity
            WHERE datname = current_database()
                AND $1 = ANY (pg_blocking_pids(pid))
        ) AS "blocking!"
        "#,
        blocker_pid
    )
    .fetch_one(pool)
    .await
    .expect("failed to inspect pg_stat_activity")
}

pub(crate) async fn idempotency_record_count(pool: &PgPool, operation_key: &str) -> i64 {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM admin_idempotency_records
        WHERE operation_key = $1
        "#,
        operation_key
    )
    .fetch_one(pool)
    .await
    .expect("failed to count idempotency records")
}

/// A worker that died mid-job: attempt consumed, lease already expired.
pub(crate) async fn simulate_crashed_worker(
    pool: &PgPool,
    announcement_id: uuid::Uuid,
    attempts: i16,
) {
    sqlx::query!(
        r#"
        UPDATE admin_announcement_deliveries
        SET status = 'processing',
            attempt_count = $2,
            lease_token = gen_random_uuid(),
            lease_expires_at = now() - interval '1 second'
        WHERE announcement_id = $1
        "#,
        announcement_id,
        attempts
    )
    .execute(pool)
    .await
    .expect("failed to simulate crashed worker");
}
