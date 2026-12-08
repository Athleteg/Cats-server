use crate::config::{AppEnv, ConfigError, DatabaseSettings, EmailClientSettings, FromEnv};

/// `announcement_worker`: no session/CSRF keys, no public base URL.
pub struct EmailWorkerConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
    pub email_client: EmailClientSettings,
}

impl EmailWorkerConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        self.database.validate_for(self.app_env)?;
        self.email_client.validate_for(self.app_env)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EmailClientEnv;
    use sqlx::postgres::PgSslMode;

    fn config(ssl: PgSslMode, email_env: EmailClientEnv) -> EmailWorkerConfig {
        EmailWorkerConfig {
            app_env: AppEnv::Prod,
            database: DatabaseSettings::for_test(ssl),
            email_client: EmailClientSettings::for_test(email_env, "https://api.postmarkapp.com"),
        }
    }

    fn is_inconsistent(result: Result<(), ConfigError>) -> bool {
        matches!(result, Err(ConfigError::Inconsistent(_)))
    }

    #[test]
    fn valid_prod_config_passes() {
        assert!(
            config(PgSslMode::VerifyFull, EmailClientEnv::Http)
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn prod_applies_the_database_tls_rule() {
        assert!(is_inconsistent(
            config(PgSslMode::Prefer, EmailClientEnv::Http).validate()
        ));
    }

    #[test]
    fn prod_applies_the_email_client_rule() {
        assert!(is_inconsistent(
            config(PgSslMode::VerifyFull, EmailClientEnv::Dev).validate()
        ));
    }
}
