use super::ConfigError;

/// Loads and validates a value from environment variables.
pub trait FromEnv: Sized {
    fn from_env() -> Result<Self, ConfigError>;
}
