use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum SavedResponseError {
    #[error("status code {0} is outside 200..=599")]
    InvalidStatusCode(u16),

    #[error("stored status code {0} is negative")]
    NegativeStatusCode(i16),

    #[error("response body exceeds 64 KiB")]
    BodyTooLarge,

    #[error("header value contains forbidden bytes")]
    InvalidHeaderValue,

    #[error("header value exceeds 4 KiB")]
    HeaderValueTooLarge,

    #[error("redirect target must be an application-relative path")]
    InvalidRedirectPath,

    #[error("stored header is not replayable")]
    UnknownHeader,

    #[error("stored response contains a duplicate header")]
    DuplicateHeader,
}
