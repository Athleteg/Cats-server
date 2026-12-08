use super::flow;
use crate::common::{TestApp, TestSession, helpers};
use secrecy::{ExposeSecret, SecretString};

pub(crate) struct TestAdmin {
    pub(crate) username: String,
    pub(crate) password: String,
}

impl TestAdmin {
    async fn create(pool: &sqlx::PgPool) -> Self {
        let admin = Self {
            username: uuid::Uuid::new_v4().to_string(),
            password: uuid::Uuid::new_v4().to_string(),
        };
        let password = SecretString::from(admin.password.as_str());
        // Argon2 is CPU-bound: keep it off the runtime that also drives the app.
        let hash = tokio::task::spawn_blocking(move || cats::common::hash_password(password))
            .await
            .expect("hashing task panicked")
            .expect("failed to hash password");

        sqlx::query!(
            r#"
            INSERT INTO admin_users (username, password_hash)
            VALUES ($1, $2)
            "#,
            admin.username,
            hash.expose_secret(),
        )
        .execute(pool)
        .await
        .expect("failed to insert admin");
        admin
    }

    pub(crate) fn credentials(&self) -> serde_json::Value {
        self.credentials_with(&self.password)
    }

    pub(crate) fn credentials_with(&self, password: &str) -> serde_json::Value {
        serde_json::json!({ "username": &self.username, "password": password })
    }
}

/// `TestApp` plus one seeded admin. Composition, not `Deref`: `test.app.*` vs `test.admin`.
pub(crate) struct AdminTestApp {
    pub(crate) app: TestApp,
    pub(crate) admin: TestAdmin,
}

impl AdminTestApp {
    pub(crate) async fn spawn_app() -> Self {
        let app = TestApp::spawn_app().await;
        let admin = TestAdmin::create(&app.db_pool).await;
        Self { app, admin }
    }

    pub(crate) async fn create_admin(&self) -> TestAdmin {
        TestAdmin::create(&self.app.db_pool).await
    }

    /// Logs `admin` in on `session` and asserts success.
    pub(crate) async fn login(&self, session: &TestSession, admin: &TestAdmin) {
        let response = flow::post_login(session, &admin.credentials()).await;
        helpers::assert_is_redirect_to(&response, flow::DASHBOARD);
    }

    /// A fresh browser logged in as the seeded admin.
    pub(crate) async fn admin_session(&self) -> TestSession {
        let session = self.app.new_session();
        self.login(&session, &self.admin).await;
        session
    }
}
