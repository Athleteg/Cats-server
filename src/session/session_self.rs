use super::{
    session_error::SessionError,
    session_principal::{AdminPrincipal, SessionPrincipal},
};
use actix_session::SessionExt;
use actix_web::FromRequest;
use std::future::{Ready, ready};

const SESSION_PRINCIPAL_KEY: &str = "session_principal";

pub(crate) struct Session(actix_session::Session);

impl Session {
    pub(crate) fn from_http_request(req: &actix_web::HttpRequest) -> Self {
        Self(req.get_session())
    }
}

impl Session {
    pub(crate) fn insert<T>(&self, key: &str, val: T) -> Result<(), SessionError>
    where
        T: serde::Serialize,
    {
        self.0.insert(key, val).map_err(SessionError::NotSerialized)
    }

    pub(crate) fn take<T>(&self, key: &str) -> Result<Option<T>, SessionError>
    where
        T: serde::de::DeserializeOwned,
    {
        let val = match self.0.get(key) {
            Ok(val) => val,
            Err(source) => {
                // Prevent an incompatible old value from causing repeated
                // deserialization errors on every request.
                self.0.remove(key);

                return Err(SessionError::NotDeserialized(source));
            }
        };

        if val.is_some() {
            self.0.remove(key);
        }

        Ok(val)
    }

    pub(crate) fn establish_admin(
        &self,
        admin_id: uuid::Uuid,
        session_epoch: i32,
    ) -> Result<(), SessionError> {
        self.establish(SessionPrincipal::Admin(AdminPrincipal::new(
            admin_id,
            session_epoch,
        )))
    }

    pub(crate) fn principal(&self) -> Result<Option<SessionPrincipal>, SessionError> {
        self.0
            .get(SESSION_PRINCIPAL_KEY)
            .map_err(SessionError::NotDeserialized)
    }

    pub(crate) fn purge(&self) {
        self.0.purge();
    }

    /// Logs out: drops ALL session data (principal included) but keeps the session
    /// writable, so a flash can be attached to the logout redirect.
    ///
    /// Not `purge()`: after it, actix-session ignores `insert`, so the flash would be
    /// silently lost. With `CookieSessionStore` both are equivalent security-wise.
    pub(crate) fn reset(&self) {
        self.0.clear();
        self.0.renew();
    }

    fn establish(&self, principal: SessionPrincipal) -> Result<(), SessionError> {
        self.0.clear();
        self.insert(SESSION_PRINCIPAL_KEY, principal)?;
        self.0.renew();

        Ok(())
    }
}

impl FromRequest for Session {
    type Error = <actix_session::Session as FromRequest>::Error;
    type Future = Ready<Result<Self, Self::Error>>;

    fn from_request(
        req: &actix_web::HttpRequest,
        _payload: &mut actix_web::dev::Payload,
    ) -> Self::Future {
        ready(Ok(Self::from_http_request(req)))
    }
}
