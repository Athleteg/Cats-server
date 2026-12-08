//! Public routes only the `api` crate hits. One function = one HTTP request, no assertions.
use crate::common::TestSession;

pub(crate) const HEALTH_LIVE: &str = "/health/live";
pub(crate) const HEALTH_READY: &str = "/health/ready";

pub(crate) async fn get_liveness(session: &TestSession) -> reqwest::Response {
    session.get(HEALTH_LIVE).await
}

pub(crate) async fn get_readiness(session: &TestSession) -> reqwest::Response {
    session.get(HEALTH_READY).await
}
