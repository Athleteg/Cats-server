//! Multi-step announcement fixtures shared by `announcements.rs` and `announcement_deliveries.rs`.
//! Fixtures ASSERT their own success and return values, never a `Response`.
//! If a test needs the response, that step is the Act: call `flow` directly.
use super::{
    AdminTestApp,
    flow::{self, AnnouncementAction},
};
use crate::common::{TestSession, helpers, html};
use std::collections::HashMap;

pub(crate) const TITLE: &str = "Announcement title";
pub(crate) const TEXT: &str = "Announcement body as plain text";
pub(crate) const HTML: &str = "<p>Announcement body as HTML</p>";

pub(crate) type Form = HashMap<String, String>;

pub(crate) fn with_content(mut form: Form) -> Form {
    form.insert("title".into(), TITLE.into());
    form.insert("text_content".into(), TEXT.into());
    form.insert("html_content".into(), HTML.into());
    form
}

/// Create form as rendered (fresh idempotency key + CSRF token), with content filled in.
pub(crate) async fn create_form(session: &TestSession) -> Form {
    let page = flow::get_announcements_html(session).await;
    with_content(html::form_fields(&page, flow::CREATE_DRAFT))
}

/// Hidden fields of one action form on the details page.
pub(crate) async fn action_form(
    session: &TestSession,
    id: uuid::Uuid,
    action: AnnouncementAction,
) -> Form {
    let page = flow::get_announcement_html(session, id).await;
    html::form_fields(&page, &action.path(id))
}

/// Asserts `303 -> /admin/announcements/{uuid}` and returns the id.
pub(crate) fn assert_redirect_to_announcement(response: &reqwest::Response) -> uuid::Uuid {
    let location = helpers::redirect_location(response);
    location
        .strip_prefix(flow::ANNOUNCEMENTS)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|id| id.parse().ok())
        .unwrap_or_else(|| panic!("expected redirect to an announcement, got {location}"))
}

pub(crate) async fn create_draft(session: &TestSession) -> uuid::Uuid {
    let response = flow::post_create_draft(session, &create_form(session).await).await;
    assert_redirect_to_announcement(&response)
}

pub(crate) async fn publish_draft(session: &TestSession, id: uuid::Uuid) {
    let form = action_form(session, id, AnnouncementAction::Publish).await;
    let response =
        flow::post_announcement_action(session, id, AnnouncementAction::Publish, &form).await;
    helpers::assert_is_redirect_to(&response, &flow::announcement_path(id));
}

pub(crate) async fn create_and_publish(test: &AdminTestApp) -> uuid::Uuid {
    let session = test.admin_session().await;
    let id = create_draft(&session).await;
    publish_draft(&session, id).await;
    id
}
