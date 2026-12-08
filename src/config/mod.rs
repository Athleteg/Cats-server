//! Configuration loaded from environment variables.
//!
//! - `settings`: one struct per group of related variables. Each parses its own
//!   variables and owns the rules about them.
//! - `process`: one config per binary (least privilege). Each loads only the
//!   settings that binary needs and applies the rules relevant to it.
mod app_env;
mod config_error;
mod env_var;
mod from_env;
mod process;
mod settings;

pub use app_env::AppEnv;
pub use config_error::ConfigError;
pub use from_env::FromEnv;
pub use process::{ApiConfig, ConfirmationWorkerConfig, DatabaseConfig, EmailWorkerConfig};
pub use settings::{
    AppSettings, DatabasePoolSettings, DatabaseSettings, EmailClientEnv, EmailClientSettings,
};
