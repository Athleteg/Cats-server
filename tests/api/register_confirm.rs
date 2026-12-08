use crate::common::{
    TestApp,
    users::{self, ConfirmationLinks, flow},
};
use wiremock::{Mock, ResponseTemplate, matchers};

const VALID_BODY: &str = "username=Testable%20User&email=testable_user%40gmail.com";

#[tokio::test]
async fn confirmations_without_token_are_rejected_with_400() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let session = app.new_session();

    // Act
    let response = session.get(flow::CONFIRM).await;

    // Assert
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn confirmation_link_points_to_this_app() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let expected = app.new_session().url(flow::CONFIRM);

    // Act
    let links = register_and_get_links(&app).await;

    // Assert - Must not link to a foreign host
    assert_eq!(links.html_link.host(), expected.host());
    assert_eq!(links.html_link.path(), expected.path());
}

#[tokio::test]
async fn clicking_on_the_confirmation_link_confirms_a_user() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let links = register_and_get_links(&app).await;

    // Act
    let response = reqwest::get(links.html_link).await.expect("request failed");

    // Assert
    assert_eq!(response.status(), 200);
    let saved = sqlx::query!("SELECT email, username, status FROM users")
        .fetch_one(&app.db_pool)
        .await
        .expect("Failed to fetch saved user");
    assert_eq!(saved.username, "Testable User");
    assert_eq!(saved.email, "testable_user@gmail.com");
    assert_eq!(saved.status, "confirmed");
}

#[tokio::test]
async fn confirmation_link_is_single_use_and_not_cached() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let links = register_and_get_links(&app).await;

    // Act 1 - First click
    let response = reqwest::get(links.html_link.clone())
        .await
        .expect("request failed");

    // Assert 1
    assert_eq!(response.status(), 200);
    let cache_control = response.headers().get(reqwest::header::CACHE_CONTROL);
    assert_eq!(cache_control.expect("Cache-Control"), "no-store");

    // Act 2 - Second click
    let response = reqwest::get(links.html_link).await.expect("request failed");

    // Assert 2 - Token was consumed
    assert_eq!(response.status(), 400);
}

#[tokio::test]
async fn expired_confirmation_token_is_rejected_with_400_and_leaves_user_pending() {
    let app = TestApp::spawn_app().await;
    let links = register_and_get_links(&app).await;

    sqlx::query!(
        r#"
        UPDATE user_email_verification_tokens
        SET created_at = now() - interval '2 days',
            expires_at = now() - interval '1 second'
        "#
    )
    .execute(&app.db_pool)
    .await
    .unwrap();

    let response = reqwest::get(links.html_link).await.expect("request failed");
    assert_eq!(response.status(), 400);

    let status = sqlx::query_scalar!("SELECT status FROM users")
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(status, "pending_confirmation");
}

#[tokio::test]
async fn when_two_confirmation_emails_are_sent_either_link_works_and_second_click_fails() {
    let app = TestApp::spawn_app().await;
    let first_links = register_and_get_links(&app).await;

    // Simulate cooldown elapsed -> user requests a second confirmation email
    sqlx::query!("UPDATE user_confirmation_emails SET created_at = now() - interval '6 minutes'")
        .execute(&app.db_pool)
        .await
        .unwrap();
    Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.mock_email_server)
        .await;
    assert_eq!(
        flow::post_register(&app.new_session(), VALID_BODY)
            .await
            .status(),
        200
    );
    users::run_confirmation_worker_until(&app, "second email sent", async || {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "c!" FROM user_confirmation_emails WHERE status = 'sent'"#
        )
        .fetch_one(&app.db_pool)
        .await
        .unwrap()
            == 2
    })
    .await;

    let requests = app.mock_email_server.received_requests().await.unwrap();
    let second_links = ConfirmationLinks::extract(&requests[1], app.address.port());
    assert_ne!(first_links.html_link, second_links.html_link);

    // Clicking the OLDER link still works!
    assert_eq!(
        reqwest::get(first_links.html_link).await.unwrap().status(),
        200
    );
    // Clicking the NEWER link afterwards is rejected (and consumes the spare token)
    assert_eq!(
        reqwest::get(second_links.html_link).await.unwrap().status(),
        400
    );
    let remaining_tokens =
        sqlx::query_scalar!(r#"SELECT count(*) AS "c!" FROM user_email_verification_tokens"#)
            .fetch_one(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(remaining_tokens, 0);
}

#[tokio::test]
async fn malformed_or_unknown_tokens_are_rejected_with_400() {
    // Arrange
    let app = TestApp::spawn_app().await;
    let session = app.new_session();
    let cases = [
        ("short".to_owned(), "wrong length"),
        (format!("{}!", "a".repeat(24)), "invalid character"),
        ("a".repeat(25), "well-formed but unknown"),
    ];

    for (token, case) in cases {
        // Act
        let response = flow::get_confirm(&session, &token).await;

        // Assert
        assert_eq!(response.status(), 400, "case: {case}");
    }
}

// HELPERS:
/// Registers a user, runs the confirmation worker, and extracts the emailed links.
async fn register_and_get_links(app: &TestApp) -> ConfirmationLinks {
    let _guard = Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount_as_scoped(&app.mock_email_server)
        .await;
    let response = flow::post_register(&app.new_session(), VALID_BODY).await;
    assert_eq!(response.status(), 200, "registration must succeed");

    users::run_confirmation_worker_until(app, "confirmation email delivered", async || {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "c!" FROM user_confirmation_emails WHERE status = 'sent'"#
        )
        .fetch_one(&app.db_pool)
        .await
        .unwrap()
            == 1
    })
    .await;

    let requests = app.mock_email_server.received_requests().await.unwrap();
    ConfirmationLinks::extract(requests.last().expect("email request"), app.address.port())
}
