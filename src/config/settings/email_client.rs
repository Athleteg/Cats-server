use crate::config::{AppEnv, ConfigError, FromEnv, env_var};
use secrecy::SecretString;
use std::{str::FromStr, time::Duration};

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

    /// PROD must really send email, and only over TLS (the request carries the API token).
    pub(in crate::config) fn validate_for(&self, app_env: AppEnv) -> Result<(), ConfigError> {
        if !app_env.is_prod() {
            return Ok(());
        }
        if self.env == EmailClientEnv::Dev {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires EMAIL_CLIENT_ENV=HTTP (DEV client does not send emails)"
                    .to_owned(),
            ));
        }
        if !is_https(&self.base_url) {
            return Err(ConfigError::Inconsistent(
                "APP_ENV=PROD requires an https EMAIL_CLIENT_BASE_URL".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Parsed, not prefix-matched: rejects garbage and normalises scheme case.
fn is_https(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|u| u.scheme() == "https")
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

#[cfg(test)]
impl EmailClientSettings {
    pub(in crate::config) fn for_test(env: EmailClientEnv, base_url: &str) -> Self {
        Self {
            env,
            base_url: base_url.to_owned(),
            sender_email: "cats@example.com".to_owned(),
            auth_token: SecretString::from("token"),
            response_timeout: Duration::from_secs(10),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_inconsistent(result: Result<(), ConfigError>) -> bool {
        matches!(result, Err(ConfigError::Inconsistent(_)))
    }

    #[test]
    fn env_parses() {
        assert_eq!(
            "http".parse::<EmailClientEnv>().unwrap(),
            EmailClientEnv::Http
        );
        assert_eq!(
            " Dev ".parse::<EmailClientEnv>().unwrap(),
            EmailClientEnv::Dev
        );
        assert!("smtp".parse::<EmailClientEnv>().is_err());
    }

    #[test]
    fn prod_accepts_http_client_over_https() {
        let s = EmailClientSettings::for_test(EmailClientEnv::Http, "https://api.postmarkapp.com");
        assert!(s.validate_for(AppEnv::Prod).is_ok());
    }

    #[test]
    fn prod_rejects_the_dev_client() {
        let s = EmailClientSettings::for_test(EmailClientEnv::Dev, "https://api.postmarkapp.com");
        assert!(is_inconsistent(s.validate_for(AppEnv::Prod)));
    }

    #[test]
    fn prod_rejects_a_non_https_provider_url() {
        for bad in ["http://api.postmarkapp.com", "not a url", "httpsx://evil"] {
            let s = EmailClientSettings::for_test(EmailClientEnv::Http, bad);
            assert!(is_inconsistent(s.validate_for(AppEnv::Prod)), "{bad:?}");
        }
    }

    #[test]
    fn scheme_case_is_normalised() {
        let s = EmailClientSettings::for_test(EmailClientEnv::Http, "HTTPS://api.postmarkapp.com");
        assert!(s.validate_for(AppEnv::Prod).is_ok());
    }

    #[test]
    fn dev_and_test_allow_local_settings() {
        for app_env in [AppEnv::Dev, AppEnv::Test] {
            let s = EmailClientSettings::for_test(EmailClientEnv::Dev, "http://127.0.0.1:8000");
            assert!(s.validate_for(app_env).is_ok(), "{app_env:?}");
        }
    }
}
