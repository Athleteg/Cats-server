use crate::config::{AppEnv, ConfigError, DatabaseSettings, FromEnv};

/// `maintenance_worker` and `create_admin`: database access only.
pub struct DatabaseConfig {
    pub app_env: AppEnv,
    pub database: DatabaseSettings,
}

impl DatabaseConfig {
    fn validate(&self) -> Result<(), ConfigError> {
        self.database.validate_for(self.app_env)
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgSslMode;

    fn config(ssl: PgSslMode) -> DatabaseConfig {
        DatabaseConfig {
            app_env: AppEnv::Prod,
            database: DatabaseSettings::for_test(ssl),
        }
    }

    #[test]
    fn valid_prod_config_passes() {
        assert!(config(PgSslMode::VerifyFull).validate().is_ok());
    }

    #[test]
    fn prod_applies_the_database_tls_rule() {
        assert!(matches!(
            config(PgSslMode::Disable).validate(),
            Err(ConfigError::Inconsistent(_))
        ));
    }
}
