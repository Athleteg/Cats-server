//! Generic harness for running any background worker inside a test.
//! Domain-free: each suite writes a small adapter (e.g. `admin/support/delivery_worker.rs`).
use super::{TestApp, helpers};
use std::{fmt::Debug, future::Future, time::Duration};
use tokio_util::sync::CancellationToken;
use cats::{
    config::{self, FromEnv},
    database,
    email_client::EmailClient,
};

pub(crate) const WORKER_TIMEOUT: Duration = Duration::from_secs(15);

impl TestApp {
    /// Pool with the production worker profile, pointed at this test's database.
    pub(crate) async fn worker_db_pool(&self) -> sqlx::PgPool {
        let settings = config::DatabaseSettings::from_env()
            .expect("database settings")
            .with_database_name(self.db_name.clone());
        database::create_worker_db_pool_and_connect(&settings)
            .await
            .expect("failed to create worker pool")
    }

    /// Built from the same env as the API (sender, timeout, token), pointed at the mock.
    pub(crate) fn mock_email_client(&self) -> EmailClient {
        let settings = config::EmailClientSettings::from_env()
            .expect("email client settings")
            .with_base_url(self.mock_email_server.uri());
        let client = EmailClient::try_from(settings).expect("failed to create email client");
        assert!(
            matches!(client, EmailClient::Http(_)),
            "tests require EMAIL_CLIENT_ENV=HTTP: the DEV client never reaches the mock"
        );
        client
    }

    /// Pool with the production maintenance profile, pointed at this test's database.
    pub(crate) async fn maintenance_db_pool(&self) -> sqlx::PgPool {
        let settings = config::DatabaseSettings::from_env()
            .expect("database settings")
            .with_database_name(self.db_name.clone());
        database::create_maintenance_db_pool_and_connect(&settings)
            .await
            .expect("failed to create maintenance pool")
    }
}

/// Runs a worker until `condition` holds, then cancels it and waits for a clean stop.
///
/// The worker runs on the test task (no `tokio::spawn`), so its future need not be `Send`.
/// If the worker exits before the condition holds, the test fails with its result.
pub(crate) async fn run_until<S, W, E, F>(start: S, what: &str, condition: F)
where
    S: FnOnce(CancellationToken) -> W,
    W: Future<Output = Result<(), E>>,
    E: Debug,
    F: AsyncFnMut() -> bool,
{
    let token = CancellationToken::new();
    let worker = start(token.clone());
    tokio::pin!(worker);

    tokio::select! {
        result = &mut worker => panic!("worker stopped before `{what}`: {result:?}"),
        () = helpers::wait_until(WORKER_TIMEOUT, what, condition) => {}
    }

    token.cancel();
    tokio::time::timeout(WORKER_TIMEOUT, worker)
        .await
        .expect("worker ignored cancellation")
        .expect("worker exited with an error");
}
