use std::time::Duration;

pub(crate) fn redirect_location(response: &reqwest::Response) -> &str {
    assert_eq!(
        response.status(),
        303,
        "expected 303 See Other, got {}",
        response.status()
    );
    response
        .headers()
        .get(reqwest::header::LOCATION)
        .expect("303 response without Location header")
        .to_str()
        .expect("Location header is not ASCII")
}

pub(crate) fn assert_is_redirect_to(response: &reqwest::Response, location: &str) {
    assert_eq!(redirect_location(response), location);
}

/// Polls `condition` until it holds; panics with `what` on timeout.
pub(crate) async fn wait_until<F>(timeout: Duration, what: &str, mut condition: F)
where
    F: AsyncFnMut() -> bool,
{
    tokio::time::timeout(timeout, async {
        while !condition().await {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for: {what}"));
}
