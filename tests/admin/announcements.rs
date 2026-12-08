//! Admin announcement API: drafts, CSRF, idempotency, optimistic locking, publishing.
//! Delivery is the worker's job: see `announcement_deliveries.rs`.
use crate::common::{helpers, html, users};
use crate::support::{
    AdminTestApp,
    announcements::{self, Form},
    db,
    flow::{self, AnnouncementAction},
};
use std::time::Duration;
use wiremock::{Mock, ResponseTemplate, matchers};

#[tokio::test]
async fn unauthenticated_requests_are_redirected_to_login() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.app.new_session();

    // Act 1 - Open the announcements list
    let response = flow::get_announcements(&session).await;

    // Assert 1
    helpers::assert_is_redirect_to(&response, flow::LOGIN);

    // Act 2 - Submit a draft
    let form = announcements::with_content(Form::new());
    let response = flow::post_create_draft(&session, &form).await;

    // Assert 2 - Redirected and nothing written
    helpers::assert_is_redirect_to(&response, flow::LOGIN);
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 0);
}

#[tokio::test]
async fn create_draft_rejects_invalid_csrf_tokens() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let other_admin = test.create_admin().await;
    let other_session = test.app.new_session();
    test.login(&other_session, &other_admin).await;
    let valid = announcements::create_form(&session).await;
    let foreign = announcements::create_form(&other_session).await["csrf_token"].clone();
    let cases = [
        (String::new(), "empty"),
        (tamper_expiry(&valid["csrf_token"]), "tampered"),
        (foreign, "issued to another admin"),
    ];

    for (token, case) in cases {
        let mut form = valid.clone();
        form.insert("csrf_token".into(), token);

        // Act
        let response = flow::post_create_draft(&session, &form).await;

        // Assert
        assert_eq!(response.status(), 403, "case: {case}");
    }
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 0);
}

#[tokio::test]
async fn csrf_token_is_bound_to_its_action() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let edit_form = announcements::action_form(&session, id, AnnouncementAction::Edit).await;
    let mut form = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    form.insert("csrf_token".into(), edit_form["csrf_token"].clone());

    // Act - Publish with the edit form's token
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &form).await;

    // Assert
    assert_eq!(response.status(), 403);
    assert!(db::deliveries(&test.app.db_pool, id).await.is_empty());
}

#[tokio::test]
async fn invalid_draft_payload_returns_400() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let mut blank = announcements::create_form(&session).await;
    blank.insert("title".into(), "   ".into());
    let mut missing = announcements::create_form(&session).await;
    missing.remove("html_content");

    for (form, case) in [(blank, "blank title"), (missing, "missing html_content")] {
        // Act
        let response = flow::post_create_draft(&session, &form).await;

        // Assert
        assert_eq!(response.status(), 400, "case: {case}");
    }
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 0);
}

#[tokio::test]
async fn create_draft_is_idempotent() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let form = announcements::create_form(&session).await;

    // Act 1 - Submit the form
    let response = flow::post_create_draft(&session, &form).await;

    // Assert 1
    let id = announcements::assert_redirect_to_announcement(&response);

    // Act 2 - Submit the same form again
    let response = flow::post_create_draft(&session, &form).await;

    // Assert 2 - Replayed: same draft, no second row
    let replayed = announcements::assert_redirect_to_announcement(&response);
    assert_eq!(replayed, id, "replay must target the same draft");
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 1);
    let page = flow::get_announcement_html(&session, id).await;
    html::assert_flash(&page, html::FlashLevel::Info, "Announcement draft created.");
}

#[tokio::test]
async fn reusing_idempotency_key_with_different_payload_returns_422() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let form = announcements::create_form(&session).await;
    let response = flow::post_create_draft(&session, &form).await;
    announcements::assert_redirect_to_announcement(&response);
    let mut changed = form.clone();
    changed.insert("title".into(), "A different title".into());

    // Act
    let response = flow::post_create_draft(&session, &changed).await;

    // Assert
    assert_eq!(response.status(), 422);
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 1);
}

#[tokio::test]
async fn editing_a_draft_updates_content_and_version() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let mut form = announcements::with_content(
        announcements::action_form(&session, id, AnnouncementAction::Edit).await,
    );
    form.insert("title".into(), "Edited title".into());

    // Act
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Edit, &form).await;

    // Assert
    helpers::assert_is_redirect_to(&response, &flow::announcement_path(id));
    let stored = db::announcement(&test.app.db_pool, id).await;
    assert_eq!(stored.title, "Edited title");
    assert_eq!(stored.ver, 2);

    let page = flow::get_announcement_html(&session, id).await;
    html::assert_flash(&page, html::FlashLevel::Info, "Announcement draft saved.");
}

#[tokio::test]
async fn draft_can_be_deleted() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let form = announcements::action_form(&session, id, AnnouncementAction::Delete).await;

    // Act
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Delete, &form).await;

    // Assert
    helpers::assert_is_redirect_to(&response, flow::ANNOUNCEMENTS);

    let page = flow::get_announcements_html(&session).await;
    html::assert_flash(&page, html::FlashLevel::Info, "Announcement draft deleted.");

    assert_eq!(db::announcement_count(&test.app.db_pool).await, 0);
    assert_eq!(flow::get_announcement(&session, id).await.status(), 404);
}

#[tokio::test]
async fn publish_queues_only_confirmed_users_and_sends_nothing_synchronously() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let confirmed = users::create_confirmed_user(&test.app, 1).await;
    users::create_unconfirmed_user(&test.app, 2).await;
    let _no_sync_send = Mock::given(matchers::any())
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount_as_scoped(&test.app.mock_email_server)
        .await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let form = announcements::action_form(&session, id, AnnouncementAction::Publish).await;

    // Act
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &form).await;

    // Assert
    helpers::assert_is_redirect_to(&response, &flow::announcement_path(id));
    let rows = db::deliveries(&test.app.db_pool, id).await;
    assert_eq!(rows.len(), 1, "only the confirmed user is a recipient");
    assert_eq!(rows[0].status, "pending");
    assert_eq!(rows[0].attempt_count, 0);
    assert_eq!(rows[0].recipient_email.as_deref(), Some(confirmed.as_str()));
    let page = flow::get_announcement_html(&session, id).await;
    html::assert_flash(
        &page,
        html::FlashLevel::Info,
        "Announcement published and delivery queued.",
    );
    assert!(page.contains("This announcement has been published."));
}

#[tokio::test]
async fn publishing_again_with_a_new_key_does_not_duplicate_deliveries() {
    // Arrange - Two page loads = two idempotency keys (e.g. two browser tabs)
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let first = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    let second = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    assert_ne!(first["idempotency_key"], second["idempotency_key"]);
    let details = flow::announcement_path(id);

    // Act 1 - Publish from the first tab
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &first).await;

    // Assert 1
    helpers::assert_is_redirect_to(&response, &details);

    // Act 2 - Publish from the second tab
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &second).await;

    // Assert 2 - Already published: same redirect, no new deliveries
    helpers::assert_is_redirect_to(&response, &details);
    assert_eq!(db::deliveries(&test.app.db_pool, id).await.len(), 1);
}

#[tokio::test]
async fn stale_version_is_rejected_with_409() {
    // Arrange - Capture the publish form at version 1, then edit to version 2
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let stale_publish = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    let edit = announcements::with_content(
        announcements::action_form(&session, id, AnnouncementAction::Edit).await,
    );
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Edit, &edit).await;
    helpers::assert_is_redirect_to(&response, &flow::announcement_path(id));

    // Act
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &stale_publish)
            .await;

    // Assert
    assert_eq!(response.status(), 409);
    assert!(db::deliveries(&test.app.db_pool, id).await.is_empty());
}

#[tokio::test]
async fn published_announcement_cannot_be_edited_or_deleted() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let edit = announcements::with_content(
        announcements::action_form(&session, id, AnnouncementAction::Edit).await,
    );
    let delete = announcements::action_form(&session, id, AnnouncementAction::Delete).await;
    announcements::publish_draft(&session, id).await;

    // Act 1 - Edit
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Edit, &edit).await;

    // Assert 1
    assert_eq!(response.status(), 409);

    // Act 2 - Delete
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Delete, &delete).await;

    // Assert 2
    assert_eq!(response.status(), 409);
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 1);
}

#[tokio::test]
async fn drafts_are_private_until_published() {
    // Arrange
    let test = AdminTestApp::spawn_app().await;
    let author_session = test.admin_session().await;
    let other_admin = test.create_admin().await;
    let other_session = test.app.new_session();
    test.login(&other_session, &other_admin).await;
    let id = announcements::create_draft(&author_session).await;

    // Act 1 - Another admin opens the draft
    let response = flow::get_announcement(&other_session, id).await;

    // Assert 1
    assert_eq!(response.status(), 404);

    // Act 2 - The author publishes; the other admin opens it again
    announcements::publish_draft(&author_session, id).await;
    let response = flow::get_announcement(&other_session, id).await;

    // Assert 2
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn duplicate_publish_while_first_is_in_flight_gets_409_then_replays() {
    // Arrange - Hold the row so the first request blocks AFTER taking the advisory lock
    let test = AdminTestApp::spawn_app().await;
    users::create_confirmed_user(&test.app, 1).await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let form = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    let details = flow::announcement_path(id);
    let mut blocker = test.app.db_pool.begin().await.expect("begin");
    db::lock_announcement_row(&mut blocker, id).await;
    let blocker_pid = db::backend_pid(&mut blocker).await;

    // Act 1 - First request starts and blocks on our row lock
    let first = {
        let (session, form) = (session.clone(), form.clone());
        tokio::spawn(async move {
            flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &form).await
        })
    };
    helpers::wait_until(
        Duration::from_secs(5),
        "first publish blocked by our row lock",
        async || db::is_blocking_others(&test.app.db_pool, blocker_pid).await,
    )
    .await;

    // Act 2 - Duplicate waits LOCK_WAIT (5s) on the advisory lock, then gives up
    let second = tokio::time::timeout(
        Duration::from_secs(10),
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &form),
    )
    .await
    .expect("duplicate request hung");

    // Assert 2
    assert_eq!(second.status(), 409);
    let retry_after = second.headers().get(reqwest::header::RETRY_AFTER);
    assert_eq!(retry_after.expect("Retry-After"), "5");

    // Act 3 - Release the lock and let the first request finish
    blocker.rollback().await.expect("rollback");
    let first = tokio::time::timeout(Duration::from_secs(10), first)
        .await
        .expect("first request hung")
        .expect("first request panicked");

    // Assert 3
    helpers::assert_is_redirect_to(&first, &details);

    // Act 4 - Client retries after Retry-After
    let replay =
        flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &form).await;

    // Assert 4 - Replayed, not re-executed
    helpers::assert_is_redirect_to(&replay, &details);
    assert_eq!(db::deliveries(&test.app.db_pool, id).await.len(), 1);
}

#[tokio::test]
async fn failed_operation_is_not_stored_under_its_idempotency_key() {
    // Arrange - Publish form captured at v1 becomes stale after an edit
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let id = announcements::create_draft(&session).await;
    let stale = announcements::action_form(&session, id, AnnouncementAction::Publish).await;
    let edit = announcements::with_content(
        announcements::action_form(&session, id, AnnouncementAction::Edit).await,
    );
    let response =
        flow::post_announcement_action(&session, id, AnnouncementAction::Edit, &edit).await;
    helpers::assert_is_redirect_to(&response, &flow::announcement_path(id));

    for attempt in 1..=2 {
        // Act - Same key twice
        let response =
            flow::post_announcement_action(&session, id, AnnouncementAction::Publish, &stale).await;

        // Assert - Re-executed every time (409), never replayed or stored
        assert_eq!(response.status(), 409, "attempt {attempt}");
    }
    let stored =
        db::idempotency_record_count(&test.app.db_pool, "admin.publish_announcement_draft.v1")
            .await;
    assert_eq!(stored, 0);
}

#[tokio::test]
async fn idempotency_keys_are_scoped_per_admin() {
    // Arrange - Two admins submit with the SAME idempotency key
    let test = AdminTestApp::spawn_app().await;
    let first = test.admin_session().await;
    let other_admin = test.create_admin().await;
    let second = test.app.new_session();
    test.login(&second, &other_admin).await;
    let form_a = announcements::create_form(&first).await;
    let mut form_b = announcements::create_form(&second).await;
    form_b.insert("idempotency_key".into(), form_a["idempotency_key"].clone());

    // Act
    let id_a = announcements::assert_redirect_to_announcement(
        &flow::post_create_draft(&first, &form_a).await,
    );
    let id_b = announcements::assert_redirect_to_announcement(
        &flow::post_create_draft(&second, &form_b).await,
    );

    // Assert - Both executed; no cross-admin replay
    assert_ne!(id_a, id_b);
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 2);
}

#[tokio::test]
async fn csrf_token_is_bound_to_its_announcement() {
    // Arrange - Delete token of draft A used on draft B
    let test = AdminTestApp::spawn_app().await;
    let session = test.admin_session().await;
    let a = announcements::create_draft(&session).await;
    let b = announcements::create_draft(&session).await;
    let form_a = announcements::action_form(&session, a, AnnouncementAction::Delete).await;
    let mut form_b = announcements::action_form(&session, b, AnnouncementAction::Delete).await;
    form_b.insert("csrf_token".into(), form_a["csrf_token"].clone());

    // Act
    let response =
        flow::post_announcement_action(&session, b, AnnouncementAction::Delete, &form_b).await;

    // Assert
    assert_eq!(response.status(), 403);
    assert_eq!(db::announcement_count(&test.app.db_pool).await, 2);
}

// HELPERS:
/// Moves the expiry 1s earlier: still inside the TTL window, so only the HMAC can reject it.
fn tamper_expiry(token: &str) -> String {
    let mut parts: Vec<String> = token.split('.').map(str::to_owned).collect();
    let expiry: u64 = parts[1].parse().expect("csrf expiry");
    parts[1] = (expiry - 1).to_string();
    parts.join(".")
}
