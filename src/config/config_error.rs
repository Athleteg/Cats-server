/// Every variant names the env variable, so a startup failure is
/// immediately actionable. Secret values are never included.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Variable is not set at all.
    #[error("missing environment variable {var}")]
    Missing { var: &'static str },

    /// Variable is set but empty or whitespace (typical for a missing CI secret).
    #[error("environment variable {var} is empty")]
    Empty { var: &'static str },

    /// Variable is set but its value is unusable.
    #[error("invalid value for environment variable {var}: {reason}")]
    Invalid { var: &'static str, reason: String },

    /// Each variable is valid alone, but the combination is not allowed.
    #[error("inconsistent configuration: {0}")]
    Inconsistent(String),
}
