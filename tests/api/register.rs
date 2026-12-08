use crate::common::{
    TestApp,
    users::{self, ConfirmationLinks, flow},
};
use wiremock::{Mock, ResponseTemplate, matchers};

const VALID_BODY: &str = "username=Testable%20User&email=testable_user%40gmail.com";

#[tokio::test]
async fn register_persists_a_pending_user_and_outbox_job() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let session = app.new_session();

    // Act
    let response = flow::post_register(&session, VALID_BODY).await;

    // Assert
    assert_eq!(response.status(), 200);
    let saved = sqlx::query!("SELECT id, email, username, status FROM users")
        .fetch_one(&app.db_pool)
        .await
        .expect("Failed to fetch saved user");
    assert_eq!(saved.username, "Testable User");
    assert_eq!(saved.email, "testable_user@gmail.com");
    assert_eq!(saved.status, "pending_confirmation");

    let outbox = sqlx::query!(
        "SELECT user_id, recipient_email, status, attempt_count FROM user_confirmation_emails"
    )
    .fetch_one(&app.db_pool)
    .await
    .expect("Failed to fetch outbox row");
    assert_eq!(outbox.user_id, Some(saved.id));
    assert_eq!(
        outbox.recipient_email.as_deref(),
        Some("testable_user@gmail.com")
    );
    assert_eq!(outbox.status, "pending");
    assert_eq!(outbox.attempt_count, 0);
}

#[tokio::test]
async fn register_returns_400_when_data_is_missing() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    let cases = [
        ("username=Testable%20User", "missing the email"),
        ("email=testable_user%40gmail.com", "missing the name"),
        ("", "missing both"),
    ];

    for (body, case) in cases {
        // Act
        let response = flow::post_register(&session, body).await;

        // Assert
        assert_eq!(response.status(), 400, "case: {case}");
    }
}

#[tokio::test]
async fn register_returns_400_when_fields_are_present_but_invalid() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    let cases = [
        ("username=&email=ursula_le_guin%40gmail.com", "empty name"),
        ("username=Ursula&email=", "empty email"),
        (
            "username=Ursula&email=definitely-not-an-email",
            "invalid email",
        ),
    ];

    for (body, case) in cases {
        // Act
        let response = flow::post_register(&session, body).await;

        // Assert
        assert_eq!(response.status(), 400, "case: {case}");
    }
}

#[tokio::test]
async fn register_queues_outbox_without_synchronous_send_then_worker_delivers() {
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    {
        let _no_sync = Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount_as_scoped(&app.mock_email_server)
            .await;

        let response = flow::post_register(&session, VALID_BODY).await;
        assert_eq!(response.status(), 200);
    }

    mount_email_ok(&app, 1).await;
    users::run_confirmation_worker_until(&app, "outbox delivered", async || {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "c!" FROM user_confirmation_emails WHERE status = 'sent'"#
        )
        .fetch_one(&app.db_pool)
        .await
        .unwrap()
            == 1
    })
    .await;

    let request = &app.mock_email_server.received_requests().await.unwrap()[0];
    let links = ConfirmationLinks::extract(request, app.address.port());
    assert_eq!(links.html_link, links.plain_text_link);
}

#[tokio::test]
async fn duplicate_registration_returns_200_for_email_and_username_conflicts_without_enumeration() {
    let app = TestApp::spawn_app().await;
    let session = app.new_session();

    // 1. Original registration
    assert_eq!(
        flow::post_register(&session, VALID_BODY).await.status(),
        200
    );
    // 2. Exact duplicate within cooldown
    assert_eq!(
        flow::post_register(&session, VALID_BODY).await.status(),
        200
    );
    // 3. Same email, different username
    assert_eq!(
        flow::post_register(&session, "username=Other&email=testable_user%40gmail.com")
            .await
            .status(),
        200
    );
    // 4. Different email, colliding username (prevents dual-constraint enumeration oracle)
    assert_eq!(
        flow::post_register(&session, "username=Testable%20User&email=other%40gmail.com")
            .await
            .status(),
        200
    );

    let users = sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM users"#)
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    let outbox = sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_confirmation_emails"#)
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(users, 1);
    assert_eq!(outbox, 1);
}

#[tokio::test]
async fn confirmed_user_reregistration_after_cooldown_returns_200_and_never_reenqueues() {
    let app = TestApp::spawn_app().await;
    let email = users::create_confirmed_user(&app, 1).await;

    // Age the initial sent outbox row well past RESEND_COOLDOWN (5m)
    sqlx::query!("UPDATE user_confirmation_emails SET created_at = now() - interval '1 hour'")
        .execute(&app.db_pool)
        .await
        .unwrap();

    let body = format!("username=Testable%20User_1&email={email}");
    let res = flow::post_register(&app.new_session(), &body).await;
    assert_eq!(res.status(), 200);

    let total_outbox =
        sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(
        total_outbox, 1,
        "confirmed users must never receive new confirmation emails"
    );
}

#[tokio::test]
async fn unconfirmed_user_can_reenqueue_after_cooldown_and_worker_retries_transient_500() {
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    assert_eq!(
        flow::post_register(&session, VALID_BODY).await.status(),
        200
    );

    // First delivery fails transiently with 500
    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .expect(1)
        .mount(&app.mock_email_server)
        .await;

    users::run_confirmation_worker_until(&app, "rescheduled", async || {
        sqlx::query_scalar!(r#"SELECT attempt_count FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap()
            == 1
    })
    .await;

    // A 5xx is ambiguous (a gateway may answer after the provider accepted the email),
    // so the token hash is KEPT: deleting it could kill a link the user already received.
    let kept_tokens =
        sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_email_verification_tokens"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(kept_tokens, 1);

    // Make retry immediately available and let provider recover
    sqlx::query!("UPDATE user_confirmation_emails SET available_at = now()")
        .execute(&app.db_pool)
        .await
        .unwrap();
    mount_email_ok(&app, 1).await;

    users::run_confirmation_worker_until(&app, "sent on retry", async || {
        sqlx::query_scalar!(r#"SELECT status FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap()
            == "sent"
    })
    .await;

    // Age the sent row past RESEND_COOLDOWN (5m) while user is still unconfirmed -> re-register queues 2nd row
    sqlx::query!("UPDATE user_confirmation_emails SET created_at = now() - interval '6 minutes'")
        .execute(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(
        flow::post_register(&session, VALID_BODY).await.status(),
        200
    );
    let total_outbox =
        sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(total_outbox, 2);
}

#[tokio::test]
async fn permanent_provider_rejection_marks_confirmation_dead_and_deletes_token_hash() {
    let app = TestApp::spawn_app().await;
    assert_eq!(
        flow::post_register(&app.new_session(), VALID_BODY)
            .await
            .status(),
        200
    );

    Mock::given(matchers::path("/email"))
        .respond_with(ResponseTemplate::new(422).insert_header("X-PM-ApiErrorCode", "406"))
        .expect(1)
        .mount(&app.mock_email_server)
        .await;

    users::run_confirmation_worker_until(&app, "marked dead", async || {
        sqlx::query_scalar!(r#"SELECT status FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap()
            == "dead"
    })
    .await;

    let tokens =
        sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_email_verification_tokens"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(tokens, 0, "unused token hash must be deleted on Rejected");
}

#[tokio::test]
async fn confirmation_worker_skips_deleted_or_already_confirmed_users_without_sending() {
    let app = TestApp::spawn_app().await;
    let s = app.new_session();
    assert_eq!(
        flow::post_register(&s, "username=DeletedUser&email=del@gmail.com")
            .await
            .status(),
        200
    );
    assert_eq!(
        flow::post_register(&s, "username=ConfirmedUser&email=conf@gmail.com")
            .await
            .status(),
        200
    );

    sqlx::query!("DELETE FROM users WHERE email = 'del@gmail.com'")
        .execute(&app.db_pool)
        .await
        .unwrap();
    sqlx::query!("UPDATE users SET status = 'confirmed' WHERE email = 'conf@gmail.com'")
        .execute(&app.db_pool)
        .await
        .unwrap();

    let _zero_emails = Mock::given(matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount_as_scoped(&app.mock_email_server)
        .await;

    users::run_confirmation_worker_until(&app, "both skipped", async || {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "c!" FROM user_confirmation_emails WHERE status = 'skipped'"#
        )
        .fetch_one(&app.db_pool)
        .await
        .unwrap()
            == 2
    })
    .await;

    let redacted = sqlx::query_scalar!(
        "SELECT recipient_email FROM user_confirmation_emails WHERE user_id IS NULL"
    )
    .fetch_one(&app.db_pool)
    .await
    .unwrap();
    assert_eq!(redacted, None);
}

#[tokio::test]
async fn confirmation_worker_recovers_expired_lease_and_delivers() {
    let app = TestApp::spawn_app().await;
    assert_eq!(
        flow::post_register(&app.new_session(), VALID_BODY)
            .await
            .status(),
        200
    );

    sqlx::query!(
        r#"
        UPDATE user_confirmation_emails
        SET status = 'processing',
            attempt_count = 1,
            lease_token = gen_random_uuid(),
            lease_expires_at = now() - interval '1 second'
        "#
    )
    .execute(&app.db_pool)
    .await
    .unwrap();

    mount_email_ok(&app, 1).await;
    users::run_confirmation_worker_until(&app, "recovered and sent", async || {
        sqlx::query_scalar!(r#"SELECT status FROM user_confirmation_emails"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap()
            == "sent"
    })
    .await;

    let attempts = sqlx::query_scalar!(r#"SELECT attempt_count FROM user_confirmation_emails"#)
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(attempts, 2);
}

#[tokio::test]
async fn register_fails_if_there_is_a_fatal_database_error() {
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    sqlx::query!("ALTER TABLE user_confirmation_emails DROP COLUMN recipient_email;")
        .execute(&app.db_pool)
        .await
        .unwrap();

    let response = flow::post_register(&session, VALID_BODY).await;
    assert_eq!(response.status(), 500);
}

#[tokio::test]
async fn resend_with_differently_cased_email_goes_to_the_stored_address() {
    // Arrange - Registered in mixed case; first email already sent and past the cooldown
    let app = TestApp::spawn_app().await;
    let stored = "Testable_User@Gmail.com";
    let response = flow::post_register(
        &app.new_session(),
        "username=Testable%20User&email=Testable_User%40Gmail.com",
    )
    .await;
    assert_eq!(response.status(), 200);
    sqlx::query!(
        r#"
        UPDATE user_confirmation_emails
        SET status = 'sent',
            finished_at = now(),
            created_at = now() - interval '6 minutes'
        "#
    )
    .execute(&app.db_pool)
    .await
    .unwrap();

    Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .and(matchers::body_partial_json(
            serde_json::json!({ "To": stored }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.mock_email_server)
        .await;

    // Act - Same address, different case (citext: same user)
    let response = flow::post_register(
        &app.new_session(),
        "username=Testable%20User&email=testable_user%40gmail.com",
    )
    .await;
    assert_eq!(response.status(), 200);

    // The HTTP layer always answers 200 (anti-enumeration), so assert the side effect
    // directly. Fails here, not as a worker timeout, if the lookup misses the user.
    let queued = sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_confirmation_emails"#)
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(
        queued, 2,
        "resend must be queued for a case-different email"
    );

    users::run_confirmation_worker_until(&app, "resend settled", async || {
        sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "c!"
            FROM user_confirmation_emails
            WHERE status IN ('sent', 'skipped', 'dead')
            "#
        )
        .fetch_one(&app.db_pool)
        .await
        .unwrap()
            == 2
    })
    .await;

    // Assert - Delivered (not skipped) to the address exactly as stored
    let resend = sqlx::query!(
        r#"
        SELECT status, recipient_email
        FROM user_confirmation_emails
        ORDER BY id DESC
        LIMIT 1
        "#
    )
    .fetch_one(&app.db_pool)
    .await
    .unwrap();
    assert_eq!(resend.status, "sent", "resend must not be skipped");
    assert_eq!(resend.recipient_email.as_deref(), Some(stored));
}

// HELPERS:
async fn mount_email_ok(app: &TestApp, times: u64) {
    Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(times)
        .mount(&app.mock_email_server)
        .await;
}
