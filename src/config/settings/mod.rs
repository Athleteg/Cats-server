//! Building blocks: one struct per group of related env variables.
//! Each parses its own variables and owns the rules about them.
mod app;
mod database;
mod database_pool;
mod email_client;

pub use app::AppSettings;
pub use database::DatabaseSettings;
pub use database_pool::DatabasePoolSettings;
pub use email_client::{EmailClientEnv, EmailClientSettings};
