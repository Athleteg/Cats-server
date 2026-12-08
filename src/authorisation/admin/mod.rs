mod authorised_admin;
mod require_admin;

pub(crate) use authorised_admin::AuthorisedAdmin;
pub(crate) use require_admin::require_admin_access;
