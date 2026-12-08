use crate::common::{TestApp, worker};
use std::sync::Arc;
use cats::workers::announcement_deliveries;

/// Runs the real announcement-delivery worker until `condition` holds.
/// Start it AFTER publishing: an idle worker backs off polling up to 60s.
pub(crate) async fn run_until<F>(app: &TestApp, what: &str, condition: F)
where
    F: AsyncFnMut() -> bool,
{
    let pool = app.worker_db_pool().await;
    let email_client = Arc::new(app.mock_email_client());
    worker::run_until(
        |token| announcement_deliveries::run(pool.clone(), email_client, token),
        what,
        condition,
    )
    .await;
    pool.close().await;
}
