use super::{config_error::ConfigError, env_var};
use crate::models::application_base_url::ApplicationBaseUrl;
use secrecy::{ExposeSecret, SecretString};
use sqlx::postgres;
use std::{net, str::FromStr, time::Duration};

/// `actix_web::cookie::Key::from` panics below 64 bytes. Fail at config time instead.
const SECRET_KEY_MIN_BYTES: usize = 64;

pub trait FromEnv: Sized {
    fn from_env() -> Result<Self, ConfigError>;
}

// ============================================================================
// Per-process configuration (least privilege).
// Each binary reads ONLY the variables it uses, so a compromised process cannot
// read secrets it never needs.
//
// | process                    | DB | session/CSRF keys | email token | APP_BASE_URL |
// |----------------------------|----|-------------------|-------------|--------------|
// | API (`cats`)             | ✓  | ✓                 |             |              |
// | announcement_worker        | ✓  |                   | ✓           |              |
// | confirmation_emails_worker | ✓  |                   | ✓           | ✓            |
// | maintenance_worker         | ✓  |                   |             |              |
// | create_admin               | ✓  |                   |             |              |
// ============================================================================

/// HTTP API. Holds no email-provider credentials: the API never sends email.
pub struct ApiConfig {
    pub app_env: AppEnv,
    pub app: AppSettings,
    pub database: DatabaseSettings,
}

impl ApiConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        if self.app.app_session_secret_key.expose_secret()
            == self.app.app_csrf_secret_key.expose_secret()
        {
            return Err(ConfigError::Inconsistent(
                "APP_SESSION_SECRET_KEY and APP_CSRF_SECRET_KEY must differ".to_owned(),
            ));
        }
        rules::database_tls(self.app_env, &self.database)
    }
}

impl FromEnv for ApiConfig {
    fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            app_env: AppEnv::from_env()?,
            app: AppSettings::from_env()?,
            database: DatabaseSettings::from_env()?,
        };
        config.validate()?;
        Ok(config)
    }
}

/// `announcement_worker`.
pub struct EmailWorkerConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
    pub email_client: EmailClientSettings,
}

impl EmailWorkerConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        rules::database_tls(self.app_env, &self.database)?;
        rules::email_client(self.app_env, &self.email_client)
    }
}

impl FromEnv for EmailWorkerConfig {
    fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            app_env: AppEnv::from_env()?,
            database: DatabaseSettings::from_env()?,
            email_client: EmailClientSettings::from_env()?,
        };
        config.validate()?;
        Ok(config)
    }
}

/// `confirmation_emails_worker`: like [`EmailWorkerConfig`] plus the public base URL
/// embedded in confirmation links.
pub struct ConfirmationWorkerConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
    pub email_client: EmailClientSettings,
    pub base_url: ApplicationBaseUrl,
}

impl ConfirmationWorkerConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        rules::database_tls(self.app_env, &self.database)?;
        rules::email_client(self.app_env, &self.email_client)?;
        rules::public_base_url(self.app_env, &self.base_url)
    }
}

impl FromEnv for ConfirmationWorkerConfig {
    fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            app_env: AppEnv::from_env()?,
            database: DatabaseSettings::from_env()?,
            email_client: EmailClientSettings::from_env()?,
            base_url: app_base_url_from_env()?,
        };
        config.validate()?;
        Ok(config)
    }
}

/// `maintenance_worker` and `create_admin`: database only.
pub struct DatabaseConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
}

impl DatabaseConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        rules::database_tls(self.app_env, &self.database)
    }
}

impl FromEnv for DatabaseConfig {
    fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            app_env: AppEnv::from_env()?,
            database: DatabaseSettings::from_env()?,
        };
        config.validate()?;
        Ok(config)
    }
}

fn app_base_url_from_env() -> Result<ApplicationBaseUrl, ConfigError> {
    const VAR: &str = "APP_BASE_URL";
    let raw = env_var::string(VAR)?;
    ApplicationBaseUrl::parse(&raw).map_err(|e| ConfigError::Invalid {
        var: VAR,
        reason: e.to_string(),
    })
}

/// Cross-variable rules shared by the process configs. Pure: no env access.
mod rules {
    use super::{
        AppEnv, ApplicationBaseUrl, ConfigError, DatabaseSettings, EmailClientEnv,
        EmailClientSettings,
    };
    use sqlx::postgres::PgSslMode;

    pub(super) fn database_tls(app_env: AppEnv, db: &DatabaseSettings) -> Result<(), ConfigError> {
        if app_env == AppEnv::Prod
            && !matches!(db.ssl_mode, PgSslMode::VerifyFull | PgSslMode::VerifyCa)
        {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires DATABASE_SSL_MODE=verify-full (or verify-ca)".to_owned(),
            ));
        }
        Ok(())
    }

    pub(super) fn email_client(
        app_env: AppEnv,
        email: &EmailClientSettings,
    ) -> Result<(), ConfigError> {
        if app_env != AppEnv::Prod {
            return Ok(());
        }
        if email.env == EmailClientEnv::Dev {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires EMAIL_CLIENT_ENV=HTTP (DEV client does not send emails)"
                    .to_owned(),
            ));
        }
        if !is_https(&email.base_url) {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires an https EMAIL_CLIENT_BASE_URL".to_owned(),
            ));
        }
        Ok(())
    }

    pub(super) fn public_base_url(
        app_env: AppEnv,
        url: &ApplicationBaseUrl,
    ) -> Result<(), ConfigError> {
        if app_env == AppEnv::Prod && url.as_url().scheme() != "https" {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires an https APP_BASE_URL".to_owned(),
            ));
        }
        Ok(())
    }

    /// Parsed, not prefix-matched: rejects garbage and normalises scheme case.
    fn is_https(raw: &str) -> bool {
        url::Url::parse(raw).is_ok_and(|u| u.scheme() == "https")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Dev,
    Test,
    Prod,
}

impl FromEnv for AppEnv {
    fn from_env() -> Result<Self, ConfigError> {
        env_var::parse("APP_ENV")
    }
}

impl FromStr for AppEnv {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "DEV" => Ok(Self::Dev),
            "TEST" => Ok(Self::Test),
            "PROD" => Ok(Self::Prod),
            _ => Err("expected one of DEV, TEST, PROD".to_owned()),
        }
    }
}

/// API-only settings: bind address and cookie/CSRF keys.
pub struct AppSettings {
    socket_addr: net::SocketAddr,
    app_session_secret_key: SecretString,
    app_csrf_secret_key: SecretString,
}

impl AppSettings {
    pub fn socket_addr(&self) -> net::SocketAddr {
        self.socket_addr
    }

    pub fn app_session_secret_key(&self) -> &SecretString {
        &self.app_session_secret_key
    }

    pub fn app_csrf_secret_key(&self) -> &SecretString {
        &self.app_csrf_secret_key
    }
}

impl FromEnv for AppSettings {
    fn from_env() -> Result<Self, ConfigError> {
        let ip: net::IpAddr = env_var::parse("APP_BIND_HOST")?;
        // Port 0 is allowed on purpose: tests bind to an OS-assigned port.
        let port: u16 = env_var::parse("APP_PORT")?;

        Ok(Self {
            socket_addr: net::SocketAddr::new(ip, port),
            app_session_secret_key: env_var::secret(
                "APP_SESSION_SECRET_KEY",
                SECRET_KEY_MIN_BYTES,
            )?,
            app_csrf_secret_key: env_var::secret("APP_CSRF_SECRET_KEY", SECRET_KEY_MIN_BYTES)?,
        })
    }
}

pub struct DatabaseSettings {
    username: String,
    password: SecretString,
    port: u16,
    host: String,
    database_name: String,
    ssl_mode: postgres::PgSslMode,
    pool: DatabasePoolSettings,
}

impl DatabaseSettings {
    pub fn connect_options(&self) -> postgres::PgConnectOptions {
        self.connect_options_with_database_name(&self.database_name)
    }

    pub fn connect_options_with_database_name(&self, val: &str) -> postgres::PgConnectOptions {
        postgres::PgConnectOptions::new()
            .username(&self.username)
            .password(self.password.expose_secret())
            .host(&self.host)
            .port(self.port)
            .database(val)
            .ssl_mode(self.ssl_mode)
    }

    pub fn pool_settings(&self) -> &DatabasePoolSettings {
        &self.pool
    }

    pub fn with_database_name(mut self, val: String) -> Self {
        self.database_name = val;
        self
    }
}

/// Parses only. Environment-dependent rules (PROD TLS) live in the process configs.
impl FromEnv for DatabaseSettings {
    fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            username: env_var::string("DATABASE_USERNAME")?,
            password: env_var::secret("DATABASE_PASSWORD", 1)?,
            port: env_var::parse("DATABASE_PORT")?,
            host: env_var::string("DATABASE_HOST")?,
            database_name: env_var::string("DATABASE_NAME")?,
            ssl_mode: env_var::parse("DATABASE_SSL_MODE")?,
            pool: DatabasePoolSettings::from_env()?,
        })
    }
}

/// Pool sizes and connection budget. Contains no secrets, so it is safe to log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabasePoolSettings {
    api_max_connections: u32,
    worker_max_connections: u32,
    api_replicas: u32,
    worker_replicas: u32,
    headroom: u32,
}

impl DatabasePoolSettings {
    /// Sanity upper bound per pool. Catches typos like 1000 instead of 10.
    pub const MAX_POOL_SIZE: u32 = 200;
    pub const MAX_REPLICAS: u32 = 100;

    /// The single validated constructor, used by `from_env` and by tests.
    pub fn new(
        api_max_connections: u32,
        worker_max_connections: u32,
        api_replicas: u32,
        worker_replicas: u32,
        headroom: u32,
    ) -> Result<Self, ConfigError> {
        use env_var::check_range;
        Ok(Self {
            api_max_connections: check_range(
                "DATABASE_API_MAX_CONNECTIONS",
                api_max_connections,
                1..=Self::MAX_POOL_SIZE,
            )?,
            worker_max_connections: check_range(
                "DATABASE_WORKER_MAX_CONNECTIONS",
                worker_max_connections,
                1..=Self::MAX_POOL_SIZE,
            )?,
            api_replicas: check_range(
                "DATABASE_API_REPLICAS",
                api_replicas,
                1..=Self::MAX_REPLICAS,
            )?,
            // 0 = no worker deployed.
            worker_replicas: check_range(
                "DATABASE_WORKER_REPLICAS",
                worker_replicas,
                0..=Self::MAX_REPLICAS,
            )?,
            headroom: check_range(
                "DATABASE_CONNECTION_HEADROOM",
                headroom,
                0..=Self::MAX_POOL_SIZE,
            )?,
        })
    }

    pub fn api_max_connections(&self) -> u32 {
        self.api_max_connections
    }

    pub fn worker_max_connections(&self) -> u32 {
        self.worker_max_connections
    }

    /// Total connections the whole deployment may open at peak.
    pub fn required_connections(&self) -> u32 {
        self.api_max_connections
            .saturating_mul(self.api_replicas)
            .saturating_add(
                self.worker_max_connections
                    .saturating_mul(self.worker_replicas),
            )
            .saturating_add(self.headroom)
    }
}

impl FromEnv for DatabasePoolSettings {
    fn from_env() -> Result<Self, ConfigError> {
        Self::new(
            env_var::parse("DATABASE_API_MAX_CONNECTIONS")?,
            env_var::parse("DATABASE_WORKER_MAX_CONNECTIONS")?,
            env_var::parse("DATABASE_API_REPLICAS")?,
            env_var::parse("DATABASE_WORKER_REPLICAS")?,
            env_var::parse("DATABASE_CONNECTION_HEADROOM")?,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailClientEnv {
    Dev,
    Http,
}

impl FromStr for EmailClientEnv {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "DEV" => Ok(Self::Dev),
            "HTTP" => Ok(Self::Http),
            _ => Err("expected one of DEV, HTTP".to_owned()),
        }
    }
}

pub struct EmailClientSettings {
    env: EmailClientEnv,
    base_url: String,
    sender_email: String,
    auth_token: SecretString,
    response_timeout: Duration,
}

impl EmailClientSettings {
    /// 100 ms .. 60 s. Outside this range it is almost certainly a typo.
    const RESPONSE_TIMEOUT_MS_RANGE: std::ops::RangeInclusive<u64> = 100..=60_000;

    pub fn into_parts(self) -> (EmailClientEnv, String, String, SecretString, Duration) {
        (
            self.env,
            self.base_url,
            self.sender_email,
            self.auth_token,
            self.response_timeout,
        )
    }

    pub fn with_base_url(mut self, val: String) -> Self {
        self.base_url = val;
        self
    }
}

impl FromEnv for EmailClientSettings {
    fn from_env() -> Result<Self, ConfigError> {
        const TIMEOUT_VAR: &str = "EMAIL_CLIENT_RESPONSE_TIMEOUT_MILISEC";
        let timeout_ms = env_var::check_range(
            TIMEOUT_VAR,
            env_var::parse::<u64>(TIMEOUT_VAR)?,
            Self::RESPONSE_TIMEOUT_MS_RANGE,
        )?;

        Ok(Self {
            env: env_var::parse("EMAIL_CLIENT_ENV")?,
            base_url: env_var::string("EMAIL_CLIENT_BASE_URL")?,
            sender_email: env_var::string("EMAIL_CLIENT_SENDER_EMAIL")?,
            auth_token: env_var::secret("EMAIL_CLIENT_AUTH_TOKEN", 1)?,
            response_timeout: Duration::from_millis(timeout_ms),
        })
    }
}

// Tests (no env mutation: set_var is racy across parallel tests).
// Configs are built directly so the PROD guard rails are tested as pure functions.
#[cfg(test)]
mod tests {
    use super::*;
    use postgres::PgSslMode;

    // --- builders ---------------------------------------------------------
    fn app(session: &str, csrf: &str) -> AppSettings {
        AppSettings {
            socket_addr: net::SocketAddr::from(([127, 0, 0, 1], 0)),
            app_session_secret_key: SecretString::from(session.to_owned()),
            app_csrf_secret_key: SecretString::from(csrf.to_owned()),
        }
    }

    fn valid_app() -> AppSettings {
        app(&"s".repeat(64), &"c".repeat(64))
    }

    fn database(ssl_mode: PgSslMode) -> DatabaseSettings {
        DatabaseSettings {
            username: "app".to_owned(),
            password: SecretString::from("pw"),
            port: 5432,
            host: "db".to_owned(),
            database_name: "cats".to_owned(),
            ssl_mode,
            pool: DatabasePoolSettings::new(10, 12, 1, 1, 10).unwrap(),
        }
    }

    fn email(env: EmailClientEnv, base_url: &str) -> EmailClientSettings {
        EmailClientSettings {
            env,
            base_url: base_url.to_owned(),
            sender_email: "cats@example.com".to_owned(),
            auth_token: SecretString::from("token"),
            response_timeout: Duration::from_secs(10),
        }
    }

    fn prod_email() -> EmailClientSettings {
        email(EmailClientEnv::Http, "https://api.postmarkapp.com")
    }

    fn base_url(raw: &str) -> ApplicationBaseUrl {
        ApplicationBaseUrl::parse(raw).unwrap()
    }

    fn api(app_env: AppEnv, ssl: PgSslMode) -> ApiConfig {
        ApiConfig {
            app_env,
            app: valid_app(),
            database: database(ssl),
        }
    }

    fn email_worker(app_env: AppEnv, ssl: PgSslMode, e: EmailClientSettings) -> EmailWorkerConfig {
        EmailWorkerConfig {
            app_env,
            database: database(ssl),
            email_client: e,
        }
    }

    fn confirmation_worker(
        app_env: AppEnv,
        ssl: PgSslMode,
        e: EmailClientSettings,
        url: &str,
    ) -> ConfirmationWorkerConfig {
        ConfirmationWorkerConfig {
            app_env,
            database: database(ssl),
            email_client: e,
            base_url: base_url(url),
        }
    }

    fn db_only(app_env: AppEnv, ssl: PgSslMode) -> DatabaseConfig {
        DatabaseConfig {
            app_env,
            database: database(ssl),
        }
    }

    fn is_inconsistent(result: Result<(), ConfigError>) -> bool {
        matches!(result, Err(ConfigError::Inconsistent(_)))
    }

    // --- PROD guard rails -------------------------------------------------
    #[test]
    fn valid_prod_configs_pass() {
        let ssl = PgSslMode::VerifyFull;
        assert!(api(AppEnv::Prod, ssl).validate().is_ok());
        assert!(
            email_worker(AppEnv::Prod, ssl, prod_email())
                .validate()
                .is_ok()
        );
        assert!(
            confirmation_worker(AppEnv::Prod, ssl, prod_email(), "https://cats.example")
                .validate()
                .is_ok()
        );
        assert!(db_only(AppEnv::Prod, ssl).validate().is_ok());
    }

    #[test]
    fn identical_session_and_csrf_keys_are_rejected_in_every_env() {
        let key = "k".repeat(64);
        for app_env in [AppEnv::Dev, AppEnv::Test, AppEnv::Prod] {
            let config = ApiConfig {
                app_env,
                app: app(&key, &key),
                database: database(PgSslMode::VerifyFull),
            };
            assert!(is_inconsistent(config.validate()), "{app_env:?}");
        }
    }

    #[test]
    fn prod_requires_verified_database_tls_in_every_process() {
        let cases = [
            (PgSslMode::Disable, false),
            (PgSslMode::Allow, false),
            (PgSslMode::Prefer, false),
            (PgSslMode::Require, false),
            (PgSslMode::VerifyCa, true),
            (PgSslMode::VerifyFull, true),
        ];
        for (ssl, ok) in cases {
            let p = AppEnv::Prod;
            let url = "https://cats.example";
            assert_eq!(api(p, ssl).validate().is_ok(), ok, "api {ssl:?}");
            assert_eq!(
                email_worker(p, ssl, prod_email()).validate().is_ok(),
                ok,
                "email worker {ssl:?}"
            );
            assert_eq!(
                confirmation_worker(p, ssl, prod_email(), url)
                    .validate()
                    .is_ok(),
                ok,
                "confirmation worker {ssl:?}"
            );
            assert_eq!(db_only(p, ssl).validate().is_ok(), ok, "db only {ssl:?}");
        }
    }

    #[test]
    fn prod_email_workers_reject_the_dev_email_client() {
        let dev = || email(EmailClientEnv::Dev, "https://api.postmarkapp.com");
        let ssl = PgSslMode::VerifyFull;
        assert!(is_inconsistent(
            email_worker(AppEnv::Prod, ssl, dev()).validate()
        ));
        assert!(is_inconsistent(
            confirmation_worker(AppEnv::Prod, ssl, dev(), "https://cats.example").validate()
        ));
    }

    #[test]
    fn prod_email_workers_reject_a_non_https_provider_url() {
        let ssl = PgSslMode::VerifyFull;
        for bad in ["http://api.postmarkapp.com", "not a url", "httpsx://evil"] {
            let e = email(EmailClientEnv::Http, bad);
            assert!(
                is_inconsistent(email_worker(AppEnv::Prod, ssl, e).validate()),
                "{bad:?}"
            );
        }
        // Scheme case is normalised by the URL parser.
        let upper = email(EmailClientEnv::Http, "HTTPS://api.postmarkapp.com");
        assert!(email_worker(AppEnv::Prod, ssl, upper).validate().is_ok());
    }

    #[test]
    fn prod_confirmation_worker_rejects_an_http_public_base_url() {
        let config = confirmation_worker(
            AppEnv::Prod,
            PgSslMode::VerifyFull,
            prod_email(),
            "http://cats.example",
        );
        assert!(is_inconsistent(config.validate()));
    }

    #[test]
    fn dev_and_test_allow_local_settings() {
        for app_env in [AppEnv::Dev, AppEnv::Test] {
            let ssl = PgSslMode::Prefer;
            let local = || email(EmailClientEnv::Dev, "http://127.0.0.1:8000");
            assert!(api(app_env, ssl).validate().is_ok());
            assert!(email_worker(app_env, ssl, local()).validate().is_ok());
            assert!(
                confirmation_worker(app_env, ssl, local(), "http://localhost:8000")
                    .validate()
                    .is_ok()
            );
            assert!(db_only(app_env, ssl).validate().is_ok());
        }
    }

    // --- parsing ----------------------------------------------------------
    #[test]
    fn app_env_parses_case_insensitive_and_trimmed() {
        assert_eq!(" prod\r".parse::<AppEnv>().unwrap(), AppEnv::Prod);
        assert_eq!("Dev".parse::<AppEnv>().unwrap(), AppEnv::Dev);
        assert!("staging".parse::<AppEnv>().is_err());
    }

    #[test]
    fn email_client_env_parses() {
        assert_eq!(
            "http".parse::<EmailClientEnv>().unwrap(),
            EmailClientEnv::Http
        );
        assert!("smtp".parse::<EmailClientEnv>().is_err());
    }

    // --- pool budget ------------------------------------------------------
    #[test]
    fn pool_required_connections_single_server() {
        let s = DatabasePoolSettings::new(10, 5, 1, 1, 10).unwrap();
        assert_eq!(s.required_connections(), 25);
    }

    #[test]
    fn pool_required_connections_scaled() {
        let s = DatabasePoolSettings::new(10, 5, 4, 2, 10).unwrap();
        assert_eq!(s.required_connections(), 60);
    }

    #[test]
    fn pool_worker_replicas_may_be_zero() {
        let s = DatabasePoolSettings::new(10, 5, 1, 0, 10).unwrap();
        assert_eq!(s.required_connections(), 20);
    }

    #[test]
    fn pool_rejects_invalid_values() {
        assert!(matches!(
            DatabasePoolSettings::new(0, 5, 1, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_API_MAX_CONNECTIONS",
                ..
            })
        ));
        assert!(matches!(
            DatabasePoolSettings::new(10, 1000, 1, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_WORKER_MAX_CONNECTIONS",
                ..
            })
        ));
        assert!(matches!(
            DatabasePoolSettings::new(10, 5, 0, 1, 10),
            Err(ConfigError::Invalid {
                var: "DATABASE_API_REPLICAS",
                ..
            })
        ));
    }
}
