use serde::Serialize;

/// One browser: own cookie jar, no automatic redirects, bound to the app's base URL.
/// `clone()` shares the cookie jar (same browser, another tab).
#[derive(Clone)]
pub(crate) struct TestSession {
    client: reqwest::Client,
    base_url: reqwest::Url,
}

impl TestSession {
    pub(super) fn new(base_url: reqwest::Url) -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .cookie_store(true)
            .build()
            .expect("failed to build reqwest client");
        Self { client, base_url }
    }

    pub(crate) fn url(&self, path: &str) -> reqwest::Url {
        self.base_url
            .join(path)
            .unwrap_or_else(|e| panic!("invalid path {path:?}: {e}"))
    }

    pub(crate) async fn get(&self, path: &str) -> reqwest::Response {
        send(self.client.get(self.url(path))).await
    }

    /// Body of a page that must render. Panics with the real status instead of
    /// returning an empty body that makes every later `contains` check unreadable.
    pub(crate) async fn get_html(&self, path: &str) -> String {
        let res = self.get(path).await;
        let status = res.status();
        assert_eq!(status, 200, "GET {path}: expected 200 OK, got {status}");
        res.text().await.expect("failed to read response body")
    }

    pub(crate) async fn post(&self, path: &str) -> reqwest::Response {
        send(self.client.post(self.url(path))).await
    }

    pub(crate) async fn post_form<B>(&self, path: &str, body: &B) -> reqwest::Response
    where
        B: Serialize + ?Sized,
    {
        send(self.client.post(self.url(path)).form(body)).await
    }

    /// Pre-encoded body, for tests that must send partial or malformed forms.
    pub(crate) async fn post_urlencoded(&self, path: &str, body: &str) -> reqwest::Response {
        send(
            self.client
                .post(self.url(path))
                .header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                )
                .body(body.to_owned()),
        )
        .await
    }
}

async fn send(request: reqwest::RequestBuilder) -> reqwest::Response {
    request.send().await.expect("failed to execute request")
}
