use super::super::request_error::IdempotencyRequestError;
use super::saved_response_error::SavedResponseError;

const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_HEADER_VALUE_BYTES: usize = 4 * 1024;
const SEE_OTHER: u16 = 303;

/// A header value safe to store and replay: tab or visible ASCII/space, ≤ 4 KiB.
///
/// Invariant relied on by `http::idempotent_response`: this alphabet is a strict
/// subset of what `HeaderValue::from_str` accepts, so conversion cannot fail.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct HeaderText(String);

impl HeaderText {
    pub(in crate::idempotency) fn parse(value: String) -> Result<Self, SavedResponseError> {
        if value.len() > MAX_HEADER_VALUE_BYTES {
            return Err(SavedResponseError::HeaderValueTooLarge);
        }
        if !value
            .bytes()
            .all(|b| b == b'\t' || (b' '..=b'~').contains(&b))
        {
            return Err(SavedResponseError::InvalidHeaderValue);
        }
        Ok(Self(value))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// A framework-independent response that can be stored and replayed.
///
/// Only replay-safe headers exist, as fields, so unknown or duplicate headers
/// cannot be represented. Add a field only when a new header is genuinely needed.
///
/// Invariant: `status_code` is within `200..=599`.
pub(crate) struct SavedResponse {
    status_code: u16,
    location: Option<HeaderText>,
    content_type: Option<HeaderText>,
    body: Vec<u8>,
}

impl SavedResponse {
    /// `303 See Other` to an application-relative path, e.g. `/admin/announcements/{id}`.
    /// The only constructor available outside the idempotency module.
    pub(crate) fn redirect_to_path(path: &str) -> Result<Self, IdempotencyRequestError> {
        Self::redirect_inner(path).map_err(IdempotencyRequestError::internal)
    }

    fn redirect_inner(path: &str) -> Result<Self, SavedResponseError> {
        // Browsers treat both `//host` and `/\host` as another origin (open redirect).
        let mut bytes = path.bytes();
        if bytes.next() != Some(b'/') || matches!(bytes.next(), Some(b'/' | b'\\')) {
            return Err(SavedResponseError::InvalidRedirectPath);
        }
        Self::restore(
            SEE_OTHER,
            Some(HeaderText::parse(path.to_owned())?),
            None,
            Vec::new(),
        )
    }

    /// The single validating constructor. Used by `redirect_inner` and by the store
    /// to rebuild records read from the database.
    pub(in crate::idempotency) fn restore(
        status_code: u16,
        location: Option<HeaderText>,
        content_type: Option<HeaderText>,
        body: Vec<u8>,
    ) -> Result<Self, SavedResponseError> {
        if !(200..=599).contains(&status_code) {
            return Err(SavedResponseError::InvalidStatusCode(status_code));
        }
        if body.len() > MAX_BODY_BYTES {
            return Err(SavedResponseError::BodyTooLarge);
        }
        Ok(Self {
            status_code,
            location,
            content_type,
            body,
        })
    }
}

impl SavedResponse {
    pub(crate) fn status_code(&self) -> u16 {
        self.status_code
    }

    pub(crate) fn location(&self) -> Option<&HeaderText> {
        self.location.as_ref()
    }

    pub(crate) fn content_type(&self) -> Option<&HeaderText> {
        self.content_type.as_ref()
    }

    pub(crate) fn body(&self) -> &[u8] {
        &self.body
    }

    /// Moves the body out without copying. Read status and headers first.
    pub(crate) fn into_body(self) -> Vec<u8> {
        self.body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_accepts_application_paths() {
        let r = SavedResponse::redirect_inner("/admin/announcements/1").unwrap();
        assert_eq!(r.status_code(), 303);
        assert_eq!(r.location().unwrap().as_str(), "/admin/announcements/1");
        assert!(r.body().is_empty());
    }

    #[test]
    fn redirect_rejects_other_origins() {
        for bad in ["https://evil.com", "//evil.com", "/\\evil.com", "admin", ""] {
            assert!(
                matches!(
                    SavedResponse::redirect_inner(bad),
                    Err(SavedResponseError::InvalidRedirectPath)
                ),
                "{bad:?} must be rejected"
            );
        }
    }

    #[test]
    fn header_text_rejects_control_bytes() {
        assert!(matches!(
            HeaderText::parse("/a\r\nSet-Cookie: x".to_owned()),
            Err(SavedResponseError::InvalidHeaderValue)
        ));
    }

    #[test]
    fn restore_enforces_status_range() {
        assert!(matches!(
            SavedResponse::restore(199, None, None, Vec::new()),
            Err(SavedResponseError::InvalidStatusCode(199))
        ));
        assert!(SavedResponse::restore(599, None, None, Vec::new()).is_ok());
    }
}
