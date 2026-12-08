//! Typed, one-shot flash messages carried in the session (POST -> 303 -> GET).
//!
//! Each feature owns its message type and implements [`Flash`]. This module only provides:
//! - storage: key `flash.<SCOPE>` in the encrypted session cookie (isolated per type);
//! - freshness: messages older than `MAX_AGE_SECS` are dropped, never shown stale;
//! - rendering: the ONLY place a flash becomes HTML (always escaped).
//!
//! Rule: the flash type belongs to the page that DISPLAYS it (the redirect target),
//! not to the handler that sets it.

use crate::session::Session;
use actix_web::cookie::time::OffsetDateTime;
use serde::{Serialize, de::DeserializeOwned};
use std::borrow::Cow;

const KEY_PREFIX: &str = "flash.";
/// Generous for a 303 round-trip; short enough that an abandoned message never resurfaces.
const MAX_AGE_SECS: i64 = 5 * 60;
/// Tolerates clock differences between replicas (set on A, read on B).
const CLOCK_SKEW_SECS: i64 = 60;
const MAX_SCOPE_BYTES: usize = 64;

#[derive(Clone, Copy)]
pub(crate) enum FlashLevel {
    Info,
    Error,
}

/// Implemented by each feature's message enum.
///
/// # Persistence contract
/// Values live in browsers (inside the session cookie) for up to `MAX_AGE_SECS`.
/// Prefer unit variants. Adding variants is safe; renaming/removing one only drops
/// in-flight messages (logged, never an error response).
pub(crate) trait Flash: Serialize + DeserializeOwned {
    /// Unique, stable, `[a-z0-9._]`, 1..=64 bytes. Namespace by area:
    /// `"admin.login"`, `"user.profile"`. Validated at compile time.
    const SCOPE: &'static str;

    /// Plain text. Escaped by this module when rendered.
    fn text(&self) -> Cow<'static, str>;

    fn level(&self) -> FlashLevel {
        FlashLevel::Info
    }
}

/// Stored form. `issued_at` enforces freshness independently of the cookie TTL (7 days).
#[derive(serde::Serialize, serde::Deserialize)]
struct Envelope<F> {
    issued_at: i64,
    message: F,
}

/// Stores the message for the next page of the same scope. Last write wins.
///
/// Infallible on purpose: it decorates an operation that may already be committed.
/// Call AFTER `Session::establish_admin` / `Session::reset`: both clear the session.
pub(crate) fn set<F: Flash>(session: &Session, message: F) {
    set_at(session, message, now());
}

/// Reads and removes the message. Marks the session changed only if one was present.
pub(crate) fn take<F: Flash>(session: &Session) -> Option<F> {
    take_at(session, now())
}

/// Escaped HTML snippet, or an empty string. Pages embed it as-is.
pub(crate) fn take_html<F: Flash>(session: &Session) -> String {
    take::<F>(session).map(|m| render(&m)).unwrap_or_default()
}

fn set_at<F: Flash>(session: &Session, message: F, issued_at: i64) {
    if let Err(error) = session.insert(&key::<F>(), Envelope { issued_at, message }) {
        tracing::error!(?error, scope = F::SCOPE, "failed to store flash message");
    }
}

fn take_at<F: Flash>(session: &Session, now: i64) -> Option<F> {
    match session.take::<Envelope<F>>(&key::<F>()) {
        Ok(Some(envelope)) if is_fresh(envelope.issued_at, now) => Some(envelope.message),
        Ok(Some(_)) => {
            tracing::debug!(scope = F::SCOPE, "stale flash message dropped");
            None
        }
        Ok(None) => None,
        Err(error) => {
            // `Session::take` already removed the incompatible value.
            tracing::warn!(?error, scope = F::SCOPE, "unreadable flash message dropped");
            None
        }
    }
}

fn is_fresh(issued_at: i64, now: i64) -> bool {
    (-CLOCK_SKEW_SECS..=MAX_AGE_SECS).contains(&now.saturating_sub(issued_at))
}

fn render<F: Flash>(message: &F) -> String {
    let role = match message.level() {
        FlashLevel::Info => "status",
        FlashLevel::Error => "alert",
    };
    format!(
        r#"<p class="flash" role="{role}">{}</p>"#,
        html_escape::encode_text(&message.text())
    )
}

fn key<F: Flash>() -> String {
    // Evaluated per monomorphization: an invalid SCOPE fails the build.
    const {
        assert!(
            is_valid_scope(F::SCOPE),
            "Flash::SCOPE must be [a-z0-9._], 1..=64 bytes"
        )
    };
    format!("{KEY_PREFIX}{}", F::SCOPE)
}

const fn is_valid_scope(scope: &str) -> bool {
    let bytes = scope.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_SCOPE_BYTES {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_') {
            return false;
        }
        i += 1;
    }
    true
}

fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test::TestRequest;

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    enum A {
        Done,
        Again,
    }
    impl Flash for A {
        const SCOPE: &'static str = "test.a";
        fn text(&self) -> Cow<'static, str> {
            "<b>done</b>".into()
        }
    }

    #[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    enum B {
        Failed,
    }
    impl Flash for B {
        const SCOPE: &'static str = "test.b";
        fn text(&self) -> Cow<'static, str> {
            "failed".into()
        }
        fn level(&self) -> FlashLevel {
            FlashLevel::Error
        }
    }

    fn session() -> Session {
        Session::from_http_request(&TestRequest::default().to_http_request())
    }

    #[test]
    fn consumed_exactly_once() {
        let s = session();
        set(&s, A::Done);
        assert_eq!(take::<A>(&s), Some(A::Done));
        assert_eq!(take::<A>(&s), None);
    }

    #[test]
    fn scopes_are_isolated() {
        let s = session();
        set(&s, A::Done);
        assert_eq!(take::<B>(&s), None);
        assert_eq!(take::<A>(&s), Some(A::Done));
    }

    #[test]
    fn stale_message_is_dropped_and_removed() {
        let s = session();
        set_at(&s, A::Done, 1_000);
        assert_eq!(take_at::<A>(&s, 1_000 + MAX_AGE_SECS + 1), None);
        assert_eq!(take_at::<A>(&s, 1_000), None, "stale value must be removed");
    }

    /// Regression: logout must use `reset`, because actix-session ignores inserts after `purge`.
    #[test]
    fn survives_reset_but_not_purge() {
        let s = session();
        s.reset();
        set(&s, A::Done);
        assert_eq!(take::<A>(&s), Some(A::Done));

        let s = session();
        s.purge();
        set(&s, A::Done);
        assert_eq!(take::<A>(&s), None);
    }

    #[test]
    fn html_is_escaped_and_role_follows_level() {
        let s = session();
        set(&s, A::Done);
        let html = take_html::<A>(&s);
        assert!(html.contains("&lt;b&gt;done&lt;/b&gt;"));
        assert!(html.contains(r#"role="status""#));

        set(&s, B::Failed);
        assert!(take_html::<B>(&s).contains(r#"role="alert""#));
        assert!(take_html::<B>(&s).is_empty());
    }

    #[test]
    fn freshness_window_bounds() {
        assert!(is_fresh(1_000, 1_000));
        assert!(is_fresh(1_000, 1_000 + MAX_AGE_SECS));
        assert!(!is_fresh(1_000, 1_000 + MAX_AGE_SECS + 1));
        // Issued slightly "in the future" by a replica with a faster clock.
        assert!(is_fresh(1_000, 1_000 - CLOCK_SKEW_SECS));
        assert!(!is_fresh(1_000, 1_000 - CLOCK_SKEW_SECS - 1));
        // Saturating arithmetic: tampered/garbage timestamps never panic.
        assert!(!is_fresh(i64::MIN, i64::MAX));
        assert!(!is_fresh(i64::MAX, i64::MIN));
    }

    /// Old deploy format or corrupted value: dropped (no error response) and removed,
    /// so it cannot fail again on every request.
    #[test]
    fn unreadable_value_is_dropped_and_removed() {
        let s = session();
        s.insert(&key::<A>(), "legacy-format").unwrap();

        assert_eq!(take::<A>(&s), None);
        assert_eq!(
            s.take::<String>(&key::<A>()).unwrap(),
            None,
            "must be removed"
        );
    }

    #[test]
    fn last_write_wins_within_a_scope() {
        let s = session();
        set(&s, A::Done);
        set(&s, A::Again);
        assert_eq!(take::<A>(&s), Some(A::Again));
        assert_eq!(take::<A>(&s), None);
    }

    #[test]
    fn scope_validation() {
        let max = "a".repeat(MAX_SCOPE_BYTES);
        let too_long = "a".repeat(MAX_SCOPE_BYTES + 1);
        for ok in ["admin.login", "user_2.profile", max.as_str()] {
            assert!(is_valid_scope(ok), "{ok:?} must be accepted");
        }
        for bad in [
            "",
            "Admin.login",
            "admin login",
            "admin/login",
            too_long.as_str(),
        ] {
            assert!(!is_valid_scope(bad), "{bad:?} must be rejected");
        }
    }
}
