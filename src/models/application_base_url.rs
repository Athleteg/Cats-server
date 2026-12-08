use thiserror::Error;

/// Error returned when parsing an [`ApplicationBaseUrl`] fails.
#[derive(Debug, Error)]
pub enum ApplicationBaseUrlParseError {
    #[error("invalid application base URL")]
    InvalidUrl(#[from] url::ParseError),

    #[error("application base URL must use 'http/s', got: {0:?}")]
    InvalidScheme(String),

    #[error("application base URL must have host")]
    MissingHost,

    #[error("application base URL must not contain credentials")]
    HasCredentials,

    #[error("application base URL must not contain a path")]
    HasPath,

    #[error("application base URL must not contain a query")]
    HasQuery,

    #[error("application base URL must not contain a fragment")]
    HasFragment,
}

/// Base URL of the public application.
///
/// This URL is used to build absolute links sent to users, for example email confirmation links.
///
/// The URL must:
///
/// - use the `http` or `https` scheme;
/// - have a host;
/// - not contain credentials;
/// - not contain a path, query, or fragment.
pub struct ApplicationBaseUrl(url::Url);

impl ApplicationBaseUrl {
    /// Parses and validates an application base URL.
    ///
    /// Leading and trailing whitespace is ignored.
    ///
    /// # Errors
    ///
    /// Returns [`ApplicationBaseUrlParseError::InvalidUrl`] if `input` is not a
    /// valid URL.
    ///
    /// Returns [`ApplicationBaseUrlParseError::InvalidScheme`] if the URL does
    /// not use `http` or `https`.
    ///
    /// Returns [`ApplicationBaseUrlParseError::MissingHost`] if the URL does not
    /// have a host.
    ///
    /// Returns [`ApplicationBaseUrlParseError::HasCredentials`] if the URL
    /// contains username or password credentials.
    ///
    /// Returns [`ApplicationBaseUrlParseError::HasPath`] if the URL contains a
    /// non-root path.
    ///
    /// Returns [`ApplicationBaseUrlParseError::HasQuery`] if the URL contains a
    /// query string.
    ///
    /// Returns [`ApplicationBaseUrlParseError::HasFragment`] if the URL contains
    /// a fragment.
    pub fn parse(input: &str) -> Result<Self, ApplicationBaseUrlParseError> {
        let url = url::Url::parse(input.trim())?;

        match url.scheme() {
            "http" | "https" => {}
            other => {
                return Err(ApplicationBaseUrlParseError::InvalidScheme(
                    other.to_owned(),
                ));
            }
        }

        if !url.has_host() {
            return Err(ApplicationBaseUrlParseError::MissingHost);
        }

        if !url.username().is_empty() || url.password().is_some() {
            return Err(ApplicationBaseUrlParseError::HasCredentials);
        }

        if url.path() != "/" {
            return Err(ApplicationBaseUrlParseError::HasPath);
        }

        if url.query().is_some() {
            return Err(ApplicationBaseUrlParseError::HasQuery);
        }

        if url.fragment().is_some() {
            return Err(ApplicationBaseUrlParseError::HasFragment);
        }

        Ok(Self(url))
    }
}

impl ApplicationBaseUrl {
    /// Returns the validated application base URL.
    pub(crate) fn as_url(&self) -> &url::Url {
        &self.0
    }
}
