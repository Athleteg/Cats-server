use super::{ConfigError, FromEnv, env_var};
use std::str::FromStr;

/// Deployment environment. Drives the PROD-only guard rails in each process config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Dev,
    Test,
    Prod,
}

impl AppEnv {
    pub fn is_prod(self) -> bool {
        self == Self::Prod
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_case_insensitive_and_trimmed() {
        assert_eq!(" prod\r".parse::<AppEnv>().unwrap(), AppEnv::Prod);
        assert_eq!("Dev".parse::<AppEnv>().unwrap(), AppEnv::Dev);
        assert_eq!("test".parse::<AppEnv>().unwrap(), AppEnv::Test);
        assert!("staging".parse::<AppEnv>().is_err());
    }
}
