//! Admin password change: validation, success, and revocation of other sessions.
use crate::common::{TestSession, helpers, html};
use crate::support::{AdminTestApp, flow};

#[tokio::test]
async fn admin_must_be_logged_in_to_see_change_password_form() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();

    // Act
    let response = flow::get_change_password(&session).await;

    // Assert
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
}

#[tokio::test]
async fn admin_must_be_logged_in_to_change_its_password() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();
    let new_password = uuid::Uuid::new_v4().to_string();
    let form = serde_json::json!({
        "current_password": &test.admin.password,
        "new_password": &new_password,
        "repeat_new_password": &new_password,
        "csrf_token": "unused"
    });

    // Act
    let response = flow::post_change_password(&session, &form).await;

    // Assert - Redirected and the old password still works
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
    test.login(&test.app.new_session(), &test.admin).await;
}

#[tokio::test]
async fn new_password_fields_must_match() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let first = uuid::Uuid::new_v4().to_string();
    let second = uuid::Uuid::new_v4().to_string();
    let form = change_form(&session, &test.admin.password, &first, &second).await;

    // Act
    let response = flow::post_change_password(&session, &form).await;

    // Assert
    let flash = "You entered two different new passwords - the field values must match.";
    assert_change_rejected(&test, &session, &response, flash).await;
}

#[tokio::test]
async fn current_password_must_be_valid() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_password = uuid::Uuid::new_v4().to_string();
    let form = change_form(&session, "WRONG_PASSWORD", &new_password, &new_password).await;

    // Act
    let response = flow::post_change_password(&session, &form).await;

    // Assert
    assert_change_rejected(
        &test,
        &session,
        &response,
        "The current password is incorrect.",
    )
    .await;
}

#[tokio::test]
async fn new_password_must_have_at_least_15_chars() {
    // Arrange - Boundary: 14 chars
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_password = "a".repeat(14);
    let form = change_form(&session, &test.admin.password, &new_password, &new_password).await;

    // Act
    let response = flow::post_change_password(&session, &form).await;

    // Assert
    let flash = "Invalid new password: password must contain at least 15 chars.";
    assert_change_rejected(&test, &session, &response, flash).await;
}

#[tokio::test]
async fn new_password_must_not_exceed_128_chars() {
    // Arrange - Boundary: 129 chars
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_password = "a".repeat(129);
    let form = change_form(&session, &test.admin.password, &new_password, &new_password).await;

    // Act
    let response = flow::post_change_password(&session, &form).await;

    // Assert
    let flash = "Invalid new password: password must not exceed 128 chars.";
    assert_change_rejected(&test, &session, &response, flash).await;
}

#[tokio::test]
async fn change_password_works() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_password = uuid::Uuid::new_v4().to_string();
    let form = change_form(&session, &test.admin.password, &new_password, &new_password).await;

    // Act 1 - Change the password
    let response = flow::post_change_password(&session, &form).await;

    // Assert 1
    helpers::assert_is_redirect_to(&response, flow::PASSWORD);
    let page = flow::get_change_password_html(&session).await;
    html::assert_flash(
        &page,
        html::FlashLevel::Info,
        "Your password has been changed.",
    );

    // Act 2 - Logout
    let response = flow::post_logout(&session).await;

    // Assert 2
    helpers::assert_is_redirect_to(&response, flow::LOGIN);

    // Act 3 - Login with the new password
    let response = flow::post_login(&session, &test.admin.credentials_with(&new_password)).await;

    // Assert 3
    helpers::assert_is_redirect_to(&response, flow::DASHBOARD);
}

#[tokio::test]
async fn changing_password_revokes_other_sessions_and_old_password() {
    // Arrange - Same admin logged in from two browsers
    let test = AdminTestApp::spawn_app().await;
    let current_session = test.admin_session().await;
    let other_session = test.admin_session().await;
    let new_password = uuid::Uuid::new_v4().to_string();
    let form = change_form(
        &current_session,
        &test.admin.password,
        &new_password,
        &new_password,
    )
    .await;

    // Act
    let response = flow::post_change_password(&current_session, &form).await;

    // Assert
    helpers::assert_is_redirect_to(&response, flow::PASSWORD);
    let own = flow::get_dashboard(&current_session).await;
    assert_eq!(own.status(), 200, "own session re-established");
    helpers::assert_is_redirect_to(&flow::get_dashboard(&other_session).await, flow::LOGIN);
    let old_login = flow::post_login(&test.app.new_session(), &test.admin.credentials()).await;
    helpers::assert_is_redirect_to(&old_login, flow::LOGIN);
}

#[tokio::test]
async fn password_flash_waits_for_its_own_page() {
    // Arrange - A rejection queues a PasswordFlash
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_password = uuid::Uuid::new_v4().to_string();
    let form = change_form(&session, "WRONG_PASSWORD", &new_password, &new_password).await;
    let response = flow::post_change_password(&session, &form).await;
    helpers::assert_is_redirect_to(&response, flow::PASSWORD);

    // Act - Visit pages owned by other flash scopes first
    let login_page = flow::get_login_html(&session).await;
    let announcements_page = flow::get_announcements_html(&session).await;

    // Assert - They neither show nor consume it; its own page still does
    html::assert_no_flash(&login_page);
    html::assert_no_flash(&announcements_page);
    let page = flow::get_change_password_html(&session).await;
    html::assert_flash(
        &page,
        html::FlashLevel::Error,
        "The current password is incorrect.",
    );
}

#[tokio::test]
async fn change_password_rejects_missing_or_tampered_csrf_with_403() {
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let new_pw = uuid::Uuid::new_v4().to_string();
    let mut form = change_form(&session, &test.admin.password, &new_pw, &new_pw).await;
    form["csrf_token"] = "invalid.token.value.sig".into();

    let response = flow::post_change_password(&session, &form).await;
    assert_eq!(response.status(), 403);
    test.login(&test.app.new_session(), &test.admin).await;
}

#[tokio::test]
async fn csrf_token_minted_before_password_change_is_invalidated_by_epoch_bump() {
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;

    // Tab A loads announcement creation form under epoch 1
    let stale_draft_form = crate::support::announcements::create_form(&session).await;

    // Tab B changes password (bumps session_epoch 1 -> 2 and re-establishes session at epoch 2)
    let new_pw = uuid::Uuid::new_v4().to_string();
    let pw_form = change_form(&session, &test.admin.password, &new_pw, &new_pw).await;
    let res = flow::post_change_password(&session, &pw_form).await;
    helpers::assert_is_redirect_to(&res, flow::PASSWORD);

    // Tab A submits stale epoch-1 CSRF token on the still-logged-in epoch-2 session -> 403
    let draft_res = flow::post_create_draft(&session, &stale_draft_form).await;
    assert_eq!(draft_res.status(), 403);
}

// HELPERS:
async fn change_form(
    session: &TestSession,
    current: &str,
    new: &str,
    repeat: &str,
) -> serde_json::Value {
    let page = flow::get_change_password_html(session).await;
    let token = html::form_fields(&page, flow::PASSWORD)
        .remove("csrf_token")
        .expect("csrf_token");
    serde_json::json!({
        "current_password": current,
        "new_password": new,
        "repeat_new_password": repeat,
        "csrf_token": token
    })
}

/// Rejected with an error flash (shown once) AND the stored password is unchanged.
async fn assert_change_rejected(
    test: &AdminTestApp,
    session: &TestSession,
    response: &reqwest::Response,
    flash: &str,
) {
    helpers::assert_is_redirect_to(response, flow::PASSWORD);
    let page = flow::get_change_password_html(session).await;
    html::assert_flash(&page, html::FlashLevel::Error, flash);
    html::assert_no_flash(&flow::get_change_password_html(session).await);
    test.login(&test.app.new_session(), &test.admin).await;
}
