use super::{TestSession, db_setup, telemetry};
use cats::config::FromEnv;
use cats::{config, startup};

static TEST_ENV_FILTER_DEFAULT: &str = "info,cats=trace,sqlx=error,PERFORMANCE=debug";

pub(crate) struct TestApp {
    pub(crate) address: reqwest::Url,
    pub(crate) db_pool: sqlx::PgPool,
    pub(crate) mock_email_server: wiremock::MockServer,
    /// Only for building extra pools inside `common` (see `worker.rs`).
    pub(super) db_name: String,
}

impl TestApp {
    pub(crate) async fn spawn_app() -> Self {
        telemetry::init_test_subscriber(TEST_ENV_FILTER_DEFAULT);

        // Get test config (API only: the API holds no email credentials).
        let mut config = config::ApiConfig::from_env().expect("Failed to read config from env");

        // Set the test DB name per test
        let (database, db_name) = db_setup::configure_database_settings(config.database).await;
        config.database = database;

        // Email mock for the workers (they build their own client in `common::worker`).
        let mock_email_server = wiremock::MockServer::start().await;

        // Launch an app as a background task
        let app = startup::Application::build(config)
            .await
            .expect("Failed to build the server");
        let address = reqwest::Url::parse(&format!("http://{}", app.address()))
            .expect("Failed to parse socket address");
        let db_pool = app.pg_pool();

        tokio::spawn(app.run_until_stopped());

        Self {
            address,
            db_pool,
            mock_email_server,
            db_name,
        }
    }

    pub(crate) fn new_session(&self) -> TestSession {
        TestSession::new(self.address.clone())
    }
}
