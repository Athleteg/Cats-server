use crate::config::{AppEnv, ConfigError, DatabaseSettings, EmailClientSettings, FromEnv, env_var};
use crate::models::application_base_url::ApplicationBaseUrl;

const BASE_URL_VAR: &str = "APP_BASE_URL";

/// `confirmation_emails_worker`: like `EmailWorkerConfig`, plus the public base URL
/// embedded in confirmation links. No session/CSRF keys.
pub struct ConfirmationWorkerConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
    pub email_client: EmailClientSettings,
    pub base_url: ApplicationBaseUrl,
}

impl ConfirmationWorkerConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        self.database.validate_for(self.app_env)?;
        self.email_client.validate_for(self.app_env)?;
        validate_base_url(self.app_env, &self.base_url)
    }
}

impl FromEnv for ConfirmationWorkerConfig {
    fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            app_env: AppEnv::from_env()?,
            database: DatabaseSettings::from_env()?,
            email_client: EmailClientSettings::from_env()?,
            base_url: base_url_from_env()?,
        };
        config.validate()?;
        Ok(config)
    }
}

fn base_url_from_env() -> Result<ApplicationBaseUrl, ConfigError> {
    let raw = env_var::string(BASE_URL_VAR)?;
    ApplicationBaseUrl::parse(&raw).map_err(|e| ConfigError::Invalid {
        var: BASE_URL_VAR,
        reason: e.to_string(),
    })
}

/// Links in PROD emails carry bearer tokens: they must never point to plain HTTP.
fn validate_base_url(app_env: AppEnv, url: &ApplicationBaseUrl) -> Result<(), ConfigError> {
    if app_env.is_prod() && url.as_url().scheme() != "https" {
        return Err(ConfigError::Inconsistent(format!(
            "APP_ENV=PROD requires an https {BASE_URL_VAR}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EmailClientEnv;
    use sqlx::postgres::PgSslMode;

    fn config(
        app_env: AppEnv,
        ssl: PgSslMode,
        email_env: EmailClientEnv,
        base_url: &str,
    ) -> ConfirmationWorkerConfig {
        ConfirmationWorkerConfig {
            app_env,
            database: DatabaseSettings::for_test(ssl),
            email_client: EmailClientSettings::for_test(email_env, "https://api.postmarkapp.com"),
            base_url: ApplicationBaseUrl::parse(base_url).expect("valid base url"),
        }
    }

    fn is_inconsistent(result: Result<(), ConfigError>) -> bool {
        matches!(result, Err(ConfigError::Inconsistent(_)))
    }

    const PROD_URL: &str = "https://cats.example";

    #[test]
    fn valid_prod_config_passes() {
        let c = config(
            AppEnv::Prod,
            PgSslMode::VerifyFull,
            EmailClientEnv::Http,
            PROD_URL,
        );
        assert!(c.validate().is_ok());
    }

    #[test]
    fn prod_rejects_an_http_base_url() {
        let c = config(
            AppEnv::Prod,
            PgSslMode::VerifyFull,
            EmailClientEnv::Http,
            "http://cats.example",
        );
        assert!(is_inconsistent(c.validate()));
    }

    #[test]
    fn dev_accepts_an_http_base_url() {
        let c = config(
            AppEnv::Dev,
            PgSslMode::Prefer,
            EmailClientEnv::Dev,
            "http://localhost:8000",
        );
        assert!(c.validate().is_ok());
    }

    #[test]
    fn prod_applies_the_database_tls_rule() {
        let c = config(
            AppEnv::Prod,
            PgSslMode::Require,
            EmailClientEnv::Http,
            PROD_URL,
        );
        assert!(is_inconsistent(c.validate()));
    }

    #[test]
    fn prod_applies_the_email_client_rule() {
        let c = config(
            AppEnv::Prod,
            PgSslMode::VerifyFull,
            EmailClientEnv::Dev,
            PROD_URL,
        );
        assert!(is_inconsistent(c.validate()));
    }
}
