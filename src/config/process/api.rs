use crate::config::{AppEnv, AppSettings, ConfigError, DatabaseSettings, FromEnv};

/// HTTP API (`cats`). Holds no email-provider credentials: the API never sends email.
pub struct ApiConfig {
    pub app_env: AppEnv,
    pub app: AppSettings,
    pub database: DatabaseSettings,
}

impl ApiConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        self.database.validate_for(self.app_env)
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgSslMode;

    fn config(app_env: AppEnv, ssl: PgSslMode) -> ApiConfig {
        ApiConfig {
            app_env,
            app: AppSettings::for_test(&"s".repeat(64), &"c".repeat(64)),
            database: DatabaseSettings::for_test(ssl),
        }
    }

    #[test]
    fn valid_prod_config_passes() {
        assert!(
            config(AppEnv::Prod, PgSslMode::VerifyFull)
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn prod_applies_the_database_tls_rule() {
        assert!(matches!(
            config(AppEnv::Prod, PgSslMode::Require).validate(),
            Err(ConfigError::Inconsistent(_))
        ));
    }
}
