use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum SessionError {
    #[error("failed to serialize value for session")]
    NotSerialized(#[source] actix_session::SessionInsertError),

    #[error("failed to deserialize value from session")]
    NotDeserialized(#[source] actix_session::SessionGetError),
}
