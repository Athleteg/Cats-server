use actix_web::cookie::time;

pub(crate) const ADMIN_SESSION_MAX_AGE_SECS: i64 = 12 * 60 * 60; // 12 hours absolute limit

const CLOCK_SKEW_SECS: i64 = 60;

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) enum SessionPrincipal {
    Admin(AdminPrincipal),
    // User(UserPrincipal),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct AdminPrincipal {
    id: uuid::Uuid,
    session_epoch: i32,
    issued_at: i64,
}

impl AdminPrincipal {
    pub(super) fn new(id: uuid::Uuid, session_epoch: i32) -> Self {
        Self {
            id,
            session_epoch,
            issued_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        }
    }
}

impl AdminPrincipal {
    pub(crate) fn admin_id(&self) -> uuid::Uuid {
        self.id
    }

    pub(crate) fn session_epoch(&self) -> i32 {
        self.session_epoch
    }

    pub(crate) fn is_expired(&self, now: i64) -> bool {
        self.issued_at > now + CLOCK_SKEW_SECS
            || now.saturating_sub(self.issued_at) > ADMIN_SESSION_MAX_AGE_SECS
    }
}
