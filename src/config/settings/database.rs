use super::DatabasePoolSettings;
use crate::config::{AppEnv, ConfigError, FromEnv, env_var};
use secrecy::{ExposeSecret, SecretString};
use sqlx::postgres::{PgConnectOptions, PgSslMode};

pub struct DatabaseSettings {
    username: String,
    password: SecretString,
    port: u16,
    host: String,
    database_name: String,
    ssl_mode: PgSslMode,
    pool: DatabasePoolSettings,
}

impl DatabaseSettings {
    pub fn connect_options(&self) -> PgConnectOptions {
        self.connect_options_with_database_name(&self.database_name)
    }

    pub fn connect_options_with_database_name(&self, val: &str) -> PgConnectOptions {
        PgConnectOptions::new()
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

    /// PROD must verify the server certificate. `require` encrypts but accepts any
    /// certificate, so it does not protect against a man-in-the-middle.
    pub(in crate::config) fn validate_for(&self, app_env: AppEnv) -> Result<(), ConfigError> {
        if app_env.is_prod()
            && !matches!(self.ssl_mode, PgSslMode::VerifyFull | PgSslMode::VerifyCa)
        {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires DATABASE_SSL_MODE=verify-full (or verify-ca)".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Parses only. Environment-dependent rules run via `validate_for` in each process config.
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

#[cfg(test)]
impl DatabaseSettings {
    pub(in crate::config) fn for_test(ssl_mode: PgSslMode) -> Self {
        Self {
            username: "app".to_owned(),
            password: SecretString::from("pw"),
            port: 5432,
            host: "db".to_owned(),
            database_name: "cats".to_owned(),
            ssl_mode,
            pool: DatabasePoolSettings::new(10, 12, 1, 1, 10).expect("valid pool settings"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_MODES: [(PgSslMode, bool); 6] = [
        (PgSslMode::Disable, false),
        (PgSslMode::Allow, false),
        (PgSslMode::Prefer, false),
        (PgSslMode::Require, false),
        (PgSslMode::VerifyCa, true),
        (PgSslMode::VerifyFull, true),
    ];

    #[test]
    fn prod_requires_verified_tls() {
        for (mode, accepted) in ALL_MODES {
            let result = DatabaseSettings::for_test(mode).validate_for(AppEnv::Prod);
            assert_eq!(result.is_ok(), accepted, "{mode:?}");
        }
    }

    #[test]
    fn dev_and_test_accept_any_tls_mode() {
        for app_env in [AppEnv::Dev, AppEnv::Test] {
            for (mode, _) in ALL_MODES {
                assert!(
                    DatabaseSettings::for_test(mode)
                        .validate_for(app_env)
                        .is_ok(),
                    "{app_env:?} {mode:?}"
                );
            }
        }
    }
}
