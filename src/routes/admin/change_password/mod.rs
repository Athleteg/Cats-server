mod change_password_error;
mod domain;
mod get;
mod post;

pub(crate) mod flash;

pub(crate) use get::change_password_form;
pub(crate) use post::change_password;

pub(super) use domain::CSRF_SCOPE;
