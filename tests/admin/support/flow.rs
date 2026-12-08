//! /admin routes. One function = one HTTP request, no assertions.
use crate::common::{TestSession, html};
use serde::Serialize;

pub(crate) const LOGIN: &str = "/admin/login";
pub(crate) const LOGOUT: &str = "/admin/logout";
pub(crate) const DASHBOARD: &str = "/admin/dashboard";
pub(crate) const PASSWORD: &str = "/admin/password";
pub(crate) const ANNOUNCEMENTS: &str = "/admin/announcements";
pub(crate) const CREATE_DRAFT: &str = "/admin/announcements/drafts";

#[derive(Clone, Copy, Debug)]
pub(crate) enum AnnouncementAction {
    Edit,
    Publish,
    Delete,
}

impl AnnouncementAction {
    /// Also the `action` attribute of the matching form on the details page.
    pub(crate) fn path(self, id: uuid::Uuid) -> String {
        let segment = match self {
            Self::Edit => "edit",
            Self::Publish => "publish",
            Self::Delete => "delete",
        };
        format!("{ANNOUNCEMENTS}/{id}/{segment}")
    }
}

pub(crate) fn announcement_path(id: uuid::Uuid) -> String {
    format!("{ANNOUNCEMENTS}/{id}")
}

// --- auth ---------------------------------------------------------------
pub(crate) async fn get_login_html(s: &TestSession) -> String {
    s.get_html(LOGIN).await
}

pub(crate) async fn post_login<B: Serialize + ?Sized>(
    s: &TestSession,
    body: &B,
) -> reqwest::Response {
    s.post_form(LOGIN, body).await
}

pub(crate) async fn post_logout(s: &TestSession) -> reqwest::Response {
    let page = get_dashboard_html(s).await;
    let fields = html::form_fields(&page, LOGOUT);
    s.post_form(LOGOUT, &fields).await
}

// --- dashboard / password -----------------------------------------------
pub(crate) async fn get_dashboard(s: &TestSession) -> reqwest::Response {
    s.get(DASHBOARD).await
}

pub(crate) async fn get_dashboard_html(s: &TestSession) -> String {
    s.get_html(DASHBOARD).await
}

pub(crate) async fn get_change_password(s: &TestSession) -> reqwest::Response {
    s.get(PASSWORD).await
}

pub(crate) async fn get_change_password_html(s: &TestSession) -> String {
    s.get_html(PASSWORD).await
}

pub(crate) async fn post_change_password<B: Serialize + ?Sized>(
    s: &TestSession,
    body: &B,
) -> reqwest::Response {
    s.post_form(PASSWORD, body).await
}

// --- announcements ------------------------------------------------------
pub(crate) async fn get_announcements(s: &TestSession) -> reqwest::Response {
    s.get(ANNOUNCEMENTS).await
}

pub(crate) async fn get_announcements_html(s: &TestSession) -> String {
    s.get_html(ANNOUNCEMENTS).await
}

pub(crate) async fn get_announcement(s: &TestSession, id: uuid::Uuid) -> reqwest::Response {
    s.get(&announcement_path(id)).await
}

pub(crate) async fn get_announcement_html(s: &TestSession, id: uuid::Uuid) -> String {
    s.get_html(&announcement_path(id)).await
}

pub(crate) async fn post_create_draft<B: Serialize + ?Sized>(
    s: &TestSession,
    form: &B,
) -> reqwest::Response {
    s.post_form(CREATE_DRAFT, form).await
}

pub(crate) async fn post_announcement_action<B: Serialize + ?Sized>(
    s: &TestSession,
    id: uuid::Uuid,
    action: AnnouncementAction,
    form: &B,
) -> reqwest::Response {
    s.post_form(&action.path(id), form).await
}
