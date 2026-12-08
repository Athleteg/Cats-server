//! The users domain: routes (`flow`), confirmation links, and user fixtures.
//! Fixtures ASSERT their own success and return values, never a `Response`.
use super::super::{TestApp, worker};
use super::{flow, link_extractor::ConfirmationLinks};
use std::sync::Arc;
use cats::{models::application_base_url::ApplicationBaseUrl, workers::confirmation_emails};
use wiremock::{Mock, ResponseTemplate, matchers};

pub(crate) async fn run_confirmation_worker_until<F>(app: &TestApp, what: &str, condition: F)
where
    F: AsyncFnMut() -> bool,
{
    let pool = app.worker_db_pool().await;
    let email_client = Arc::new(app.mock_email_client());
    let base_url =
        ApplicationBaseUrl::parse(app.address.as_str().trim_end_matches('/')).expect("base url");
    worker::run_until(
        |token| confirmation_emails::run(pool.clone(), email_client, base_url, token),
        what,
        condition,
    )
    .await;
    pool.close().await;
}

/// Mount other `/email` mocks AFTER calling this: wiremock serves the first matching mock.
pub(crate) async fn create_unconfirmed_user(app: &TestApp, n: u8) -> ConfirmationLinks {
    let email = email_for(n);
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("username", &username_for(n))
        .append_pair("email", &email)
        .finish();

    let _guard = Mock::given(matchers::path("/email"))
        .and(matchers::method("POST"))
        .and(matchers::body_partial_json(
            serde_json::json!({ "To": &email }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .named("registration email")
        .expect(1)
        .mount_as_scoped(&app.mock_email_server)
        .await;

    flow::post_register(&app.new_session(), &body)
        .await
        .error_for_status()
        .expect("registration failed");

    run_confirmation_worker_until(app, "confirmation email sent", async || {
        sqlx::query_scalar!(
            r#"
            SELECT status
            FROM user_confirmation_emails
            WHERE recipient_email = $1
            ORDER BY id DESC
            LIMIT 1
            "#,
            email
        )
        .fetch_optional(&app.db_pool)
        .await
        .unwrap()
        .as_deref()
            == Some("sent")
    })
    .await;

    let requests = app
        .mock_email_server
        .received_requests()
        .await
        .expect("recording enabled");
    let request = requests
        .iter()
        .rev()
        .find(|request| {
            serde_json::from_slice::<serde_json::Value>(&request.body)
                .is_ok_and(|body| body["To"] == email.as_str())
        })
        .unwrap_or_else(|| panic!("no confirmation email captured for {email}"));
    ConfirmationLinks::extract(request, app.address.port())
}

pub(crate) async fn create_confirmed_user(app: &TestApp, n: u8) -> String {
    let links = create_unconfirmed_user(app, n).await;
    reqwest::get(links.plain_text_link)
        .await
        .expect("failed to execute request")
        .error_for_status()
        .expect("confirmation failed");
    email_for(n)
}

pub(crate) fn email_for(n: u8) -> String {
    format!("testable_user_{n}@gmail.com")
}

fn username_for(n: u8) -> String {
    format!("Testable User_{n}")
}
