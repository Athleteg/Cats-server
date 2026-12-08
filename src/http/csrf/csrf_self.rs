use super::csrf_error::{CsrfError, CsrfKeyError};
use crate::authorisation::AuthorisedAdmin;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<sha2::Sha256>;

/// Tolerates clock differences between replicas (issued on A, verified on B).
const CLOCK_SKEW_SECS: u64 = 60;

const CSRF_VER: &str = "v1";
const CSRF_DOMAIN: &[u8] = b"cats-csrf-v1";
const CSRF_NONCE_BYTES: usize = 16;
pub(crate) const CSRF_TOKEN_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_CSRF_TOKEN_BYTES: usize = 256;

const ADMIN_SUBJECT_TAG: u8 = 1;
// const USER_SUBJECT_TAG: u8 = 2;

#[derive(Clone, Copy)]
pub(crate) enum CsrfSubject {
    Admin { id: uuid::Uuid, session_epoch: i32 },
    // User(uuid::Uuid), FOR FUTURE.
}

impl CsrfSubject {
    pub(crate) fn from_admin(admin: &AuthorisedAdmin) -> Self {
        Self::Admin {
            id: admin.id(),
            session_epoch: admin.session_epoch(),
        }
    }
}

pub(crate) struct Csrf {
    key: [u8; 32],
}

impl Csrf {
    pub(crate) fn from_master_key(master_key: &[u8]) -> Result<Self, CsrfKeyError> {
        Ok(Self {
            key: derive_csrf_key(master_key)?,
        })
    }
}

impl Csrf {
    pub(crate) fn issue(&self, subject: CsrfSubject, scope: &str) -> String {
        self.issue_at(subject, scope, unix_timestamp())
    }

    pub(crate) fn verify(
        &self,
        subject: CsrfSubject,
        scope: &str,
        token: &str,
    ) -> Result<(), CsrfError> {
        self.verify_at(subject, scope, token, unix_timestamp())
    }

    pub fn issue_at(&self, subject: CsrfSubject, scope: &str, now: u64) -> String {
        let expires_at = now.saturating_add(CSRF_TOKEN_TTL.as_secs());

        // UUID v4 provides 122 random bits, which is sufficient for a per-form CSRF nonce.
        let nonce = uuid::Uuid::new_v4();

        let signature = create_hmac(&self.key, subject, scope, expires_at, nonce.as_bytes())
            .finalize()
            .into_bytes();

        format!(
            "{CSRF_VER}.{expires_at}.{}.{}",
            URL_SAFE_NO_PAD.encode(nonce.as_bytes()),
            URL_SAFE_NO_PAD.encode(signature)
        )
    }

    fn verify_at(
        &self,
        subject: CsrfSubject,
        scope: &str,
        token: &str,
        now: u64,
    ) -> Result<(), CsrfError> {
        if token.len() > MAX_CSRF_TOKEN_BYTES {
            return Err(CsrfError);
        }

        let mut parts = token.split(".");

        let ver = parts.next().ok_or(CsrfError)?;
        let expires_at: u64 = parts
            .next()
            .ok_or(CsrfError)?
            .parse()
            .map_err(|_| CsrfError)?;
        let nonce = URL_SAFE_NO_PAD
            .decode(parts.next().ok_or(CsrfError)?)
            .map_err(|_| CsrfError)?;
        let supplied_signature = URL_SAFE_NO_PAD
            .decode(parts.next().ok_or(CsrfError)?)
            .map_err(|_| CsrfError)?;

        if parts.next().is_some() || ver != CSRF_VER || nonce.len() != CSRF_NONCE_BYTES {
            return Err(CsrfError);
        }

        let maximum_expiry = now
            .saturating_add(CSRF_TOKEN_TTL.as_secs())
            .saturating_add(CLOCK_SKEW_SECS);

        if expires_at < now || expires_at > maximum_expiry {
            return Err(CsrfError);
        }

        // Verify expected signature against supplied one.
        create_hmac(&self.key, subject, scope, expires_at, &nonce)
            .verify_slice(&supplied_signature)
            .map_err(|_| CsrfError)
    }
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time is before unix epoch")
        .as_secs()
}

fn create_hmac(
    key: &[u8; 32],
    subject: CsrfSubject,
    scope: &str,
    expires_at: u64,
    nonce: &[u8],
) -> HmacSha256 {
    let mut hmac = HmacSha256::new_from_slice(key).expect("HMAC accepts a 32 byte key");
    let scope_len = u64::try_from(scope.len()).expect("a CSRF scope cannot exceed u64 bytes");

    hmac.update(CSRF_DOMAIN);
    match subject {
        CsrfSubject::Admin { id, session_epoch } => {
            hmac.update(&[ADMIN_SUBJECT_TAG]);
            hmac.update(id.as_bytes());
            hmac.update(&session_epoch.to_be_bytes());
        }
    }
    hmac.update(&scope_len.to_be_bytes());
    hmac.update(scope.as_bytes());
    hmac.update(&expires_at.to_be_bytes());
    hmac.update(nonce);

    hmac
}

const CSRF_KEY_DERIVATION_DOMAIN: &[u8] = b"cats/key-derivation/csrf-hmac-sha256/v1";

fn derive_csrf_key(master_key: &[u8]) -> Result<[u8; 32], CsrfKeyError> {
    if master_key.len() < 32 {
        return Err(CsrfKeyError::TooShort);
    }

    let mut hmac = HmacSha256::new_from_slice(master_key).expect("HMAC accepts keys of any size");
    hmac.update(CSRF_KEY_DERIVATION_DOMAIN);

    Ok(hmac.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;
    fn csrf() -> Csrf {
        Csrf::from_master_key(&[42u8; 64]).unwrap()
    }
    fn admin(n: u128) -> CsrfSubject {
        CsrfSubject::Admin {
            id: uuid::Uuid::from_u128(n),
            session_epoch: 1,
        }
    }

    #[test]
    fn round_trip() {
        let c = csrf();
        let t = c.issue_at(admin(1), "s", NOW);
        assert!(c.verify_at(admin(1), "s", &t, NOW).is_ok());
    }

    #[test]
    fn bound_to_subject_scope_and_key() {
        let c = csrf();
        let t = c.issue_at(admin(1), "admin.a", NOW);
        assert!(
            c.verify_at(admin(2), "admin.a", &t, NOW).is_err(),
            "other admin"
        );
        assert!(
            c.verify_at(admin(1), "admin.b", &t, NOW).is_err(),
            "other scope"
        );
        let other_key = Csrf::from_master_key(&[7u8; 64]).unwrap();
        assert!(
            other_key.verify_at(admin(1), "admin.a", &t, NOW).is_err(),
            "other key"
        );

        let bumped_epoch = CsrfSubject::Admin {
            id: uuid::Uuid::from_u128(1),
            session_epoch: 2,
        };
        assert!(
            c.verify_at(bumped_epoch, "admin.a", &t, NOW).is_err(),
            "bumped session_epoch must invalidate token"
        );
    }

    #[test]
    fn expiry_boundaries() {
        let c = csrf();
        let t = c.issue_at(admin(1), "s", NOW);
        let ttl = CSRF_TOKEN_TTL.as_secs();
        assert!(
            c.verify_at(admin(1), "s", &t, NOW + ttl).is_ok(),
            "last valid second"
        );
        assert!(
            c.verify_at(admin(1), "s", &t, NOW + ttl + 1).is_err(),
            "expired"
        );
    }

    #[test]
    fn small_skew_tolerated_far_future_rejected() {
        let c = csrf();
        let t = c.issue_at(admin(1), "s", NOW);
        assert!(
            c.verify_at(admin(1), "s", &t, NOW - CLOCK_SKEW_SECS)
                .is_ok()
        );
        assert!(
            c.verify_at(admin(1), "s", &t, NOW - CLOCK_SKEW_SECS - 1)
                .is_err()
        );
    }

    #[test]
    fn malformed_tokens_rejected() {
        let c = csrf();
        let t = c.issue_at(admin(1), "s", NOW);
        let p: Vec<&str> = t.split('.').collect();
        let short_nonce = URL_SAFE_NO_PAD.encode([0u8; 8]);
        let cases = [
            String::new(),
            format!("v2.{}.{}.{}", p[1], p[2], p[3]),
            format!("{t}.extra"),
            format!("{}.{}.{}", p[0], p[1], p[2]),
            format!("{}.{}.{short_nonce}.{}", p[0], p[1], p[3]),
            format!("{}.nan.{}.{}", p[0], p[2], p[3]),
            "a".repeat(MAX_CSRF_TOKEN_BYTES + 1),
        ];
        for bad in cases {
            assert!(c.verify_at(admin(1), "s", &bad, NOW).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn tokens_are_unique_and_short_keys_rejected() {
        let c = csrf();
        assert_ne!(
            c.issue_at(admin(1), "s", NOW),
            c.issue_at(admin(1), "s", NOW)
        );
        assert!(matches!(
            Csrf::from_master_key(&[0u8; 31]),
            Err(CsrfKeyError::TooShort)
        ));
    }
}
