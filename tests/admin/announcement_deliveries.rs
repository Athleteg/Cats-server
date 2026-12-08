//! Real worker + real DB: delivery outcomes after publishing.
use crate::common::users;
use crate::support::{AdminTestApp, announcements, db, delivery_worker};
use std::collections::HashMap;
use wiremock::{Mock, ResponseTemplate, matchers};

/// Must equal the worker's max attempts. Prefer importing it if the lib exposes it.
const MAX_ATTEMPTS: i16 = 8;

#[tokio::test]
async fn worker_sends_the_published_content_once() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let email = users::create_confirmed_user(&test.app, 1).await;
    Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .and(matchers::body_partial_json(serde_json::json!({
            "To": email,
            "Subject": announcements::TITLE,
            "TextBody": announcements::TEXT,
            "HtmlBody": announcements::HTML
        })))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;

    // Act
    let expected = counts(&[("sent", 1)]);
    delivery_worker::run_until(&test.app, "delivery sent", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert
    let rows = db::deliveries(&test.app.db_pool, id).await;
    assert_eq!(rows[0].attempt_count, 1);
    assert_eq!(rows[0].last_error, None);
}

#[tokio::test]
async fn transient_failure_is_retried_without_resending_to_others() {
    // Arrange - First send succeeds, second fails transiently
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    users::create_confirmed_user(&test.app, 2).await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(200))
        .up_to_n_times(1)
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;

    // Act 1 - First worker run
    let after_failure = counts(&[("sent", 1), ("pending", 1)]);
    delivery_worker::run_until(&test.app, "one sent, one rescheduled", async || {
        db::delivery_counts(&test.app.db_pool, id).await == after_failure
    })
    .await;

    // Arrange 2 - Skip the back-off; the provider recovers
    db::make_pending_deliveries_available(&test.app.db_pool, id).await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .named("retry")
        .mount(&test.app.mock_email_server)
        .await;

    // Act 2 - Second worker run
    let done = counts(&[("sent", 2)]);
    delivery_worker::run_until(&test.app, "retry sent", async || {
        db::delivery_counts(&test.app.db_pool, id).await == done
    })
    .await;

    // Assert - Failed delivery retried once; the successful one was not re-sent
    let mut attempts: Vec<i16> = db::deliveries(&test.app.db_pool, id)
        .await
        .iter()
        .map(|delivery| delivery.attempt_count)
        .collect();
    attempts.sort_unstable();
    assert_eq!(attempts, [1, 2]);
}

#[tokio::test]
async fn transient_failure_on_the_last_attempt_marks_delivery_dead() {
    // Arrange - Delivery has already used all but one attempt
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;
    db::set_attempt_count(&test.app.db_pool, id, MAX_ATTEMPTS - 1).await;

    // Act
    let expected = counts(&[("dead", 1)]);
    delivery_worker::run_until(&test.app, "delivery dead", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert - Retries exhausted: dead, not rescheduled again
    let rows = db::deliveries(&test.app.db_pool, id).await;
    assert_eq!(rows[0].attempt_count, MAX_ATTEMPTS);
    assert!(rows[0].last_error.is_some());
}

#[tokio::test]
async fn inactive_recipient_is_marked_dead_without_retry() {
    // Arrange - Postmark 406: inactive recipient (permanent)
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(422).insert_header("X-PM-ApiErrorCode", "406"))
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;

    // Act
    let expected = counts(&[("dead", 1)]);
    delivery_worker::run_until(&test.app, "delivery dead", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert
    let rows = db::deliveries(&test.app.db_pool, id).await;
    assert_eq!(rows[0].attempt_count, 1);
    assert_eq!(
        rows[0].last_error.as_deref(),
        Some("email provider request failed")
    );
}

#[tokio::test]
async fn deleted_or_changed_recipients_are_skipped() {
    // Arrange - Publish to 3 users, then delete one and change another's email
    let test = AdminTestApp::spawn_app().await;
    let keep = users::create_confirmed_user(&test.app, 1).await;
    let deleted = users::create_confirmed_user(&test.app, 2).await;
    let changed = users::create_confirmed_user(&test.app, 3).await;
    Mock::given(matchers::path("/email"))
        .and(matchers::body_partial_json(
            serde_json::json!({ "To": keep }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    Mock::given(matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .named("no other recipient")
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;
    sqlx::query!("DELETE FROM users WHERE email = $1", deleted)
        .execute(&test.app.db_pool)
        .await
        .expect("failed to delete user");
    sqlx::query!(
        "UPDATE users SET email = 'new_address@gmail.com' WHERE email = $1",
        changed
    )
    .execute(&test.app.db_pool)
    .await
    .expect("failed to change user email");

    // Act
    let expected = counts(&[("sent", 1), ("skipped", 2)]);
    delivery_worker::run_until(&test.app, "deliveries settled", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert
    let rows = db::deliveries(&test.app.db_pool, id).await;
    let redacted = rows
        .iter()
        .find(|delivery| delivery.recipient_user_id.is_none())
        .expect("deleted user's row");
    assert_eq!(
        redacted.recipient_email, None,
        "PII must be redacted on user deletion"
    );
    assert_eq!(
        redacted.last_error.as_deref(),
        Some("recipient email was redacted")
    );
    assert!(rows.iter().any(|delivery| {
        delivery.last_error.as_deref() == Some("recipient no longer exists or is not eligible")
    }));
}

#[tokio::test]
async fn expired_lease_is_recovered_and_delivered() {
    // Arrange - A crashed worker consumed attempt 1 and left an expired lease
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;
    db::simulate_crashed_worker(&test.app.db_pool, id, 1).await;

    // Act
    let expected = counts(&[("sent", 1)]);
    delivery_worker::run_until(&test.app, "recovered and sent", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert - Recovery does not consume an attempt; the re-claim does
    assert_eq!(
        db::deliveries(&test.app.db_pool, id).await[0].attempt_count,
        2
    );
}

#[tokio::test]
async fn expired_lease_on_last_attempt_is_dead_without_sending() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    Mock::given(matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&test.app.mock_email_server)
        .await;
    let id = announcements::create_and_publish(&test).await;
    db::simulate_crashed_worker(&test.app.db_pool, id, MAX_ATTEMPTS).await;

    // Act
    let expected = counts(&[("dead", 1)]);
    delivery_worker::run_until(&test.app, "dead after lease expiry", async || {
        db::delivery_counts(&test.app.db_pool, id).await == expected
    })
    .await;

    // Assert
    let rows = db::deliveries(&test.app.db_pool, id).await;
    assert_eq!(
        rows[0].last_error.as_deref(),
        Some("worker lease expired after maximum attempts")
    );
}

// HELPERS:
fn counts(pairs: &[(&str, i64)]) -> HashMap<String, i64> {
    pairs
        .iter()
        .map(|(status, n)| ((*status).to_owned(), *n))
        .collect()
}
