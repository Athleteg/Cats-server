use crate::common::{helpers, html};
use crate::support::{AdminTestApp, flow};

#[tokio::test]
async fn admin_must_be_logged_in_to_access_admin_dashboard() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();

    // Act
    let response = flow::get_dashboard(&session).await;

    // Assert
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
}

#[tokio::test]
async fn logout_action_clears_session_state() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let page = flow::get_dashboard_html(&session).await;
    assert!(page.contains(&format!("<p>Welcome {}!</p>", test.admin.username)));

    // Act 1 - Logout
    let response = flow::post_logout(&session).await;

    // Assert 1
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
    let page = flow::get_login_html(&session).await;
    // Survives reset() (purge() would have dropped it) and is shown once
    html::assert_flash(
        &page,
        html::FlashLevel::Info,
        "You have successfully logged out.",
    );
    html::assert_no_flash(&flow::get_login_html(&session).await);

    // Act 2 - Open the dashboard after logout
    let response = flow::get_dashboard(&session).await;

    // Assert 2
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
}

#[tokio::test]
async fn logout_revokes_stolen_cookie_in_other_browser_and_requires_csrf() {
    let test = AdminTestApp::spawn_app().await;
    let browser_a = test.admin_session().await;
    let stolen_cookie_browser = test.admin_session().await;

    // Forged logout without CSRF token is rejected with 403
    let forged = browser_a
        .post_form(flow::LOGOUT, &serde_json::json!({ "csrf_token": "" }))
        .await;
    assert_eq!(forged.status(), 403);

    // Legitimate logout bumps session_epoch
    let response = flow::post_logout(&browser_a).await;
    helpers::assert_is_redirect_to(&response, flow::LOGIN);

    // Previously valid session cookie in another browser is immediately revoked
    let revoked = flow::get_dashboard(&stolen_cookie_browser).await;
    helpers::assert_is_redirect_to(&revoked, flow::LOGIN);
}

#[tokio::test]
async fn dashboard_escapes_html_special_characters_in_username() {
    let test = AdminTestApp::spawn_app().await;
    sqlx::query!(
        "UPDATE admin_users SET username = $1 WHERE username = $2",
        "admin&<script>",
        test.admin.username
    )
    .execute(&test.app.db_pool)
    .await
    .unwrap();

    let session = test.app.new_session();
    let creds =
        serde_json::json!({ "username": "admin&<script>", "password": &test.admin.password });
    helpers::assert_is_redirect_to(&flow::post_login(&session, &creds).await, flow::DASHBOARD);

    let html = flow::get_dashboard_html(&session).await;
    assert!(html.contains("Welcome admin&amp;&lt;script&gt;!"));
    assert!(!html.contains("<script>"));
}

#[tokio::test]
async fn deleted_admin_with_valid_cookie_receives_404_not_redirect() {
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;

    sqlx::query!(
        "DELETE FROM admin_users WHERE username = $1",
        test.admin.username
    )
    .execute(&test.app.db_pool)
    .await
    .unwrap();

    // Hides admin area existence with 404 (with admin security headers intact)
    let res = flow::get_dashboard(&session).await;
    assert_eq!(res.status(), 404);
    assert_eq!(
        res.headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
}
