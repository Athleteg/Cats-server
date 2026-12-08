//! Real maintenance runner + real DB: what retention deletes and what it must keep.
use crate::common::{users, worker};
use crate::support::{AdminTestApp, announcements};
use cats::workers::maintenance;

#[tokio::test]
async fn retention_deletes_expired_rows_and_keeps_live_ones() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let pool = &test.app.db_pool;
    users::create_confirmed_user(&test.app, 1).await;
    users::create_confirmed_user(&test.app, 2).await;
    users::create_unconfirmed_user(&test.app, 3).await; // live token: keep
    users::create_unconfirmed_user(&test.app, 4).await; // token expired below: delete
    sqlx::query!(
        r#"
        UPDATE user_email_verification_tokens AS t
        SET created_at = now() - interval '2 days', expires_at = now() - interval '1 day'
        FROM users AS u
        WHERE u.id = t.user_id AND u.email = 'testable_user_4@gmail.com'
        "#
    )
    .execute(pool)
    .await
    .expect("expire token");

    let id = announcements::create_and_publish(&test).await; // 2 deliveries
    sqlx::query!("UPDATE admin_idempotency_records SET created_at = now() - interval '25 hours'")
        .execute(pool)
        .await
        .expect("age idempotency records");
    announcements::create_draft(&test.admin_session().await).await; // fresh record: keep

    // Old terminal announcement delivery: delete. Ancient PENDING delivery: keep (active queue).
    sqlx::query!(
        r#"
        UPDATE admin_announcement_deliveries
        SET status = 'sent', finished_at = now() - interval '91 days'
        WHERE id = (SELECT min(id) FROM admin_announcement_deliveries WHERE announcement_id = $1)
        "#,
        id
    )
    .execute(pool)
    .await
    .expect("age terminal delivery");
    sqlx::query!(
        "UPDATE admin_announcement_deliveries SET created_at = now() - interval '365 days' WHERE status = 'pending'"
    )
    .execute(pool)
    .await
    .expect("age pending delivery");

    // Age one terminal user_confirmation_emails row > 90d (delete); leave other 3 recent (keep).
    sqlx::query!(
        r#"
        UPDATE user_confirmation_emails
        SET finished_at = now() - interval '91 days'
        WHERE id = (SELECT min(id) FROM user_confirmation_emails)
        "#
    )
    .execute(pool)
    .await
    .expect("age confirmation email");

    // Act
    let maintenance_pool = test.app.maintenance_db_pool().await;
    let runner_pool = maintenance_pool.clone();
    worker::run_until(
        |token| async move {
            maintenance::run(runner_pool, token).await;
            Ok::<(), ()>(())
        },
        "retention pass",
        async || remaining(pool).await == (1, 1, 1, 3),
    )
    .await;
    maintenance_pool.close().await;

    // Assert - The survivors are the live ones
    let status = sqlx::query_scalar!("SELECT status FROM admin_announcement_deliveries")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
    let token_live = sqlx::query_scalar!(
        r#"SELECT expires_at > now() AS "live!" FROM user_email_verification_tokens"#
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(token_live);
}

#[tokio::test]
async fn stale_pending_users_purges_abandoned_accounts_but_keeps_active_tokens_and_queued_emails() {
    let test = AdminTestApp::spawn_app().await;
    let pool = &test.app.db_pool;

    // 1. Confirmed user > 8 days old -> KEEP
    let confirmed = users::create_confirmed_user(&test.app, 10).await;
    // 2. Unconfirmed > 8 days old with expired token and sent outbox -> DELETE
    users::create_unconfirmed_user(&test.app, 11).await;
    // 3. Unconfirmed > 8 days old but still has a LIVE token -> KEEP
    users::create_unconfirmed_user(&test.app, 12).await;
    // 4. Unconfirmed > 8 days old, no token yet, but PENDING outbox row -> KEEP
    sqlx::query!(
        r#"
        WITH u AS (
            INSERT INTO users (email, username, status, created_at)
            VALUES ('queued_only@gmail.com', 'Queued User', 'pending_confirmation', now() - interval '8 days')
            RETURNING id, email
        )
        INSERT INTO user_confirmation_emails (user_id, recipient_email, status)
        SELECT id, email, 'pending' FROM u
        "#
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        "UPDATE users SET created_at = now() - interval '8 days' WHERE email IN ($1, 'testable_user_11@gmail.com', 'testable_user_12@gmail.com')",
        confirmed
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        UPDATE user_email_verification_tokens AS t
        SET created_at = now() - interval '8 days', expires_at = now() - interval '7 days'
        FROM users AS u
        WHERE u.id = t.user_id AND u.email = 'testable_user_11@gmail.com'
        "#
    )
    .execute(pool)
    .await
    .unwrap();

    let maintenance_pool = test.app.maintenance_db_pool().await;
    let runner_pool = maintenance_pool.clone();
    worker::run_until(
        |token| async move {
            maintenance::run(runner_pool, token).await;
            Ok::<(), ()>(())
        },
        "stale pending user purged",
        async || {
            sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM users"#)
                .fetch_one(pool)
                .await
                .unwrap()
                == 3
        },
    )
    .await;
    maintenance_pool.close().await;

    let deleted_exists = sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM users WHERE email = 'testable_user_11@gmail.com') AS "e!""#
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!deleted_exists, "abandoned pending user must be purged");

    // Verify PII redaction trigger fired on user_confirmation_emails when user 11 was deleted
    let redacted_email = sqlx::query_scalar!(
        "SELECT recipient_email FROM user_confirmation_emails WHERE user_id IS NULL"
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(redacted_email, None);
}

/// (idempotency records, email tokens, announcement deliveries, confirmation emails)
async fn remaining(pool: &sqlx::PgPool) -> (i64, i64, i64, i64) {
    let row = sqlx::query!(
        r#"
        SELECT
            (SELECT count(*) FROM admin_idempotency_records)      AS "idem!",
            (SELECT count(*) FROM user_email_verification_tokens) AS "tokens!",
            (SELECT count(*) FROM admin_announcement_deliveries)  AS "deliveries!",
            (SELECT count(*) FROM user_confirmation_emails)       AS "confirmations!"
        "#
    )
    .fetch_one(pool)
    .await
    .expect("count");
    (row.idem, row.tokens, row.deliveries, row.confirmations)
}
