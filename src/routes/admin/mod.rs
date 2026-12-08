pub(crate) mod announcements;
mod change_password;
mod dashboard;
mod login;
mod logout;

pub(crate) use change_password::{change_password, change_password_form};
pub(crate) use dashboard::dashboard_get;
pub(crate) use login::{login, login_form};
pub(crate) use logout::logout;

#[cfg(test)]
mod tests {
    use crate::http::flash::Flash;

    /// Two types sharing a SCOPE would read each other's cookies and fail to deserialize.
    /// Add every new `Flash` impl here (a future `routes/user` gets its own list with "user.*").
    #[test]
    fn flash_scopes_are_unique() {
        let scopes = [
            <super::login::flash::LoginFlash as Flash>::SCOPE,
            <super::change_password::flash::PasswordFlash as Flash>::SCOPE,
            <super::announcements::AnnouncementFlash as Flash>::SCOPE,
        ];
        let unique: std::collections::HashSet<_> = scopes.iter().collect();
        assert_eq!(unique.len(), scopes.len(), "duplicate Flash::SCOPE");
    }
}
