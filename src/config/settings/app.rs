use crate::config::{ConfigError, FromEnv, env_var};
use secrecy::{ExposeSecret, SecretString};
use std::net;

/// `actix_web::cookie::Key::from` panics below 64 bytes. Fail at config time instead.
const SECRET_KEY_MIN_BYTES: usize = 64;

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

    /// Holds in every environment: one key must never serve two purposes.
    fn validate(&self) -> Result<(), ConfigError> {
        if self.app_session_secret_key.expose_secret() == self.app_csrf_secret_key.expose_secret() {
            return Err(ConfigError::Inconsistent(
                "APP_SESSION_SECRET_KEY and APP_CSRF_SECRET_KEY must differ".to_owned(),
            ));
        }
        Ok(())
    }
}

impl FromEnv for AppSettings {
    fn from_env() -> Result<Self, ConfigError> {
        let ip: net::IpAddr = env_var::parse("APP_BIND_HOST")?;
        // Port 0 is allowed on purpose: tests bind to an OS-assigned port.
        let port: u16 = env_var::parse("APP_PORT")?;

        let settings = Self {
            socket_addr: net::SocketAddr::new(ip, port),
            app_session_secret_key: env_var::secret(
                "APP_SESSION_SECRET_KEY",
                SECRET_KEY_MIN_BYTES,
            )?,
            app_csrf_secret_key: env_var::secret("APP_CSRF_SECRET_KEY", SECRET_KEY_MIN_BYTES)?,
        };
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(test)]
impl AppSettings {
    pub(in crate::config) fn for_test(session_key: &str, csrf_key: &str) -> Self {
        Self {
            socket_addr: net::SocketAddr::from(([127, 0, 0, 1], 0)),
            app_session_secret_key: SecretString::from(session_key.to_owned()),
            app_csrf_secret_key: SecretString::from(csrf_key.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_session_and_csrf_keys_are_rejected() {
        let key = "k".repeat(SECRET_KEY_MIN_BYTES);
        assert!(matches!(
            AppSettings::for_test(&key, &key).validate(),
            Err(ConfigError::Inconsistent(_))
        ));
    }

    #[test]
    fn distinct_keys_are_accepted() {
        let session = "s".repeat(SECRET_KEY_MIN_BYTES);
        let csrf = "c".repeat(SECRET_KEY_MIN_BYTES);
        assert!(AppSettings::for_test(&session, &csrf).validate().is_ok());
    }
}
