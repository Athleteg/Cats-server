//! Users-domain routes. In `common` because the user fixtures (`super`) and the
//! `api` suite both call them. One function = one HTTP request, no assertions.
use crate::common::TestSession;

pub(crate) const REGISTER: &str = "/auth/register";
pub(crate) const CONFIRM: &str = "/auth/register/confirm";

pub(crate) async fn post_register(session: &TestSession, body: &str) -> reqwest::Response {
    session.post_urlencoded(REGISTER, body).await
}

pub(crate) async fn get_confirm(session: &TestSession, token: &str) -> reqwest::Response {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("registration_token", token)
        .finish();
    session.get(&format!("{CONFIRM}?{query}")).await
}
