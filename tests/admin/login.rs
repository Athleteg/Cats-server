use crate::common::{helpers, html};
use crate::support::{AdminTestApp, flow};

const INVALID_CREDENTIALS: &str = "Invalid username or password.";

#[tokio::test]
async fn error_flash_message_is_shown_once() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();

    // Act 1 - Login with a wrong password
    let response = flow::post_login(&session, &test.admin.credentials_with("wrong-password")).await;

    // Assert 1 - Message travels in the encrypted session, never as a readable cookie
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
    assert!(
        response.cookies().all(|cookie| cookie.name() != "_flash"),
        "legacy _flash cookie must not be set"
    );

    // Act 2 - Follow the redirect
    let page = flow::get_login_html(&session).await;

    // Assert 2
    html::assert_flash(&page, html::FlashLevel::Error, INVALID_CREDENTIALS);

    // Act 3 - Reload the login page
    let page = flow::get_login_html(&session).await;

    // Assert 3 - Consumed
    html::assert_no_flash(&page);
}

#[tokio::test]
async fn unknown_user_and_wrong_password_are_indistinguishable() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let unknown = serde_json::json!({ "username": "nobody", "password": &test.admin.password });
    let cases = [
        (
            test.admin.credentials_with("wrong-password"),
            "wrong password",
        ),
        (unknown, "unknown user"),
    ];

    for (body, case) in cases {
        let session = test.app.new_session();

        // Act
        let response = flow::post_login(&session, &body).await;

        // Assert - Same redirect, same message
        helpers::assert_is_redirect_to(&response, flow::LOGIN);
        let page = flow::get_login_html(&session).await;
        assert_eq!(
            html::flashes(&page),
            [html::Flash::new(
                html::FlashLevel::Error,
                INVALID_CREDENTIALS
            )],
            "case: {case}"
        );
    }
}

#[tokio::test]
async fn successful_login_discards_a_pending_error_flash() {
    // Arrange - Failed attempt whose message is never viewed
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();
    let response = flow::post_login(&session, &test.admin.credentials_with("wrong-password")).await;
    helpers::assert_is_redirect_to(&response, flow::LOGIN);

    // Act - Log in successfully (establish_admin clears the session)
    test.login(&session, &test.admin).await;

    // Assert - The stale error never shows up later
    html::assert_no_flash(&flow::get_login_html(&session).await);
}

#[tokio::test]
async fn successful_login_redirects_to_dashboard() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();

    // Act
    let response = flow::post_login(&session, &test.admin.credentials()).await;

    // Assert
    helpers::assert_is_redirect_to(&response, flow::DASHBOARD);
    let page = flow::get_dashboard_html(&session).await;
    assert!(page.contains(&format!("Welcome {}", test.admin.username)));
}
