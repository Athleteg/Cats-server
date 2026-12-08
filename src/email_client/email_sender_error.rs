use reqwest::StatusCode;
use thiserror::Error;

/// Recipient suppressed (hard bounce / spam complaint / manual). The only
/// failure that is about THIS recipient rather than our account/config.
const POSTMARK_INACTIVE_RECIPIENT_CODE: u32 = 406;

/// 4xx that mean "retry later" or "our account/config is wrong" (affects all jobs).
const RETRYABLE_4XX: [StatusCode; 6] = [
    StatusCode::REQUEST_TIMEOUT,
    StatusCode::TOO_EARLY,
    StatusCode::TOO_MANY_REQUESTS,
    StatusCode::UNAUTHORIZED,
    StatusCode::FORBIDDEN,
    StatusCode::UNPROCESSABLE_ENTITY,
];

/// Classifies a failed provider request.
///
/// - 4xx: the provider rejected *our request*. Resending the same request
///   gives the same answer -> permanent for this delivery.
///   Exceptions: 408/425/429 explicitly mean "retry later".
/// - 401/403: our credentials are wrong. That is a configuration problem that
///   affects *every* job, not this one. Retry so fixing the token recovers the queue.
/// - 5xx, timeouts, connection errors: provider or network trouble -> transient.
#[derive(Debug, Error)]
pub(crate) enum EmailSenderError {
    #[error("email transport failed")]
    Transport(#[from] reqwest::Error),

    #[error("email provider rejected the request (status {status}, api code {api_code:?})")]
    Rejected {
        status: StatusCode,
        api_code: Option<u32>,
    },
}

#[derive(Debug, PartialEq)]
pub(crate) enum EmailFailureKind {
    Transient,
    Permanent,
}

impl EmailSenderError {
    pub(crate) fn kind(&self) -> EmailFailureKind {
        match self {
            Self::Transport(_) => EmailFailureKind::Transient,
            Self::Rejected {
                api_code: Some(POSTMARK_INACTIVE_RECIPIENT_CODE),
                ..
            } => EmailFailureKind::Permanent,
            Self::Rejected { status, .. }
                if status.is_server_error() || RETRYABLE_4XX.contains(status) =>
            {
                EmailFailureKind::Transient
            }
            Self::Rejected { status, .. } if status.is_client_error() => {
                EmailFailureKind::Permanent
            }
            Self::Rejected { .. } => EmailFailureKind::Transient,
        }
    }

    /// True only when the provider explicitly refused the request (4xx), so the email was
    /// certainly NOT accepted. Everything else is ambiguous:
    /// - 5xx may come from a gateway/LB after the provider already accepted the message;
    /// - transport errors and timeouts may happen after the request body was accepted.
    ///
    /// Callers use this to decide whether side effects tied to the email (e.g. a stored
    /// verification-token hash) can be safely rolled back.
    pub(crate) fn is_definitely_not_accepted(&self) -> bool {
        matches!(self, Self::Rejected { status, .. } if status.is_client_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EmailFailureKind::{Permanent as P, Transient as T};

    #[test]
    fn classification_table() {
        let cases = [
            (400, None, P),
            (404, None, P),
            (413, None, P),
            (401, None, T),
            (403, None, T),
            (408, None, T),
            (422, None, T),
            (425, None, T),
            (429, None, T),
            (500, None, T),
            (503, None, T),
            (422, Some(406), P),
            (500, Some(406), P), // inactive recipient wins
        ];
        for (status, api_code, expected) in cases {
            let err = EmailSenderError::Rejected {
                status: StatusCode::from_u16(status).unwrap(),
                api_code,
            };
            assert_eq!(
                err.kind(),
                expected,
                "status {status}, api_code {api_code:?}"
            );
        }
    }

    #[test]
    fn only_4xx_is_a_definite_non_acceptance() {
        let cases = [
            (400, true),
            (401, true),
            (422, true),
            (429, true),
            (500, false),
            (502, false),
            (503, false),
            (504, false),
        ];
        for (status, expected) in cases {
            let err = EmailSenderError::Rejected {
                status: StatusCode::from_u16(status).unwrap(),
                api_code: None,
            };
            assert_eq!(
                err.is_definitely_not_accepted(),
                expected,
                "status {status}"
            );
        }
    }
}
