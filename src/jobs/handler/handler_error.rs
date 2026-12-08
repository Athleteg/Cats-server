use std::error::Error;

#[derive(Debug)]
pub(crate) enum JobFailureKind {
    Transient,
    Permanent,
}

pub(crate) trait JobHandlerError: Error + Send + Sync + 'static {
    fn kind(&self) -> JobFailureKind;

    /// A bounded, non-sensitive operational description suitable for storage.
    fn safe_message(&self) -> &'static str;
}
