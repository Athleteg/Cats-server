/// Shared encrypted cookie store (`__Host-cats-session`) for both public/user
/// and admin flows (`__Host-` requires `Path=/`, and `actix-session` allows one
/// `SessionMiddleware` per request extension map).
///
/// The 7-day `session_ttl` is the outer cookie envelope (`max(USER_TTL, ADMIN_TTL)`).
/// Stricter role-specific lifetimes are enforced inside `SessionPrincipal`
/// (e.g., `AdminPrincipal` enforces a 12-hour absolute `issued_at` cap).
pub(crate) fn session_middleware(
    app_session_secret_key: &actix_web::cookie::Key,
) -> actix_session::SessionMiddleware<actix_session::storage::CookieSessionStore> {
    actix_session::SessionMiddleware::builder(
        actix_session::storage::CookieSessionStore::default(),
        app_session_secret_key.clone(),
    )
    .cookie_name("__Host-cats-session".into())
    .cookie_secure(true)
    .cookie_http_only(true)
    .cookie_same_site(actix_web::cookie::SameSite::Strict)
    .cookie_path("/".into())
    .cookie_content_security(actix_session::config::CookieContentSecurity::Private)
    .session_lifecycle(
        actix_session::config::PersistentSession::default()
            .session_ttl(actix_web::cookie::time::Duration::days(7)) // TODO: Check if it applies well.
            .session_ttl_extension_policy(
                actix_session::config::TtlExtensionPolicy::OnStateChanges,
            ),
    )
    .build()
}
