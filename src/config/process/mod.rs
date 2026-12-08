//! One config per binary (least privilege): each reads ONLY the variables it uses,
//! so a compromised process cannot read secrets it never needs.
//!
//! | process                    | DB | session/CSRF keys | email token | APP_BASE_URL |
//! |----------------------------|----|-------------------|-------------|--------------|
//! | API (`cats`)             | ✓  | ✓                 |             |              |
//! | announcement_worker        | ✓  |                   | ✓           |              |
//! | confirmation_emails_worker | ✓  |                   | ✓           | ✓            |
//! | maintenance_worker         | ✓  |                   |             |              |
//! | create_admin               | ✓  |                   |             |              |
mod api;
mod confirmation_worker;
mod database_only;
mod email_worker;

pub use api::ApiConfig;
pub use confirmation_worker::ConfirmationWorkerConfig;
pub use database_only::DatabaseConfig;
pub use email_worker::EmailWorkerConfig;
