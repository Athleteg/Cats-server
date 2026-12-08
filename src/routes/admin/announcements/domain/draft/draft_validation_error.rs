use thiserror::Error;

#[derive(Debug, Error)]
pub(crate) enum DraftValidationError {
    #[error("title cannot be empty")]
    EmptyTitle,

    #[error("title cannot exceed 512 bytes")]
    TitleTooLarge,

    #[error("plain-text content cannot be empty")]
    EmptyTextContent,

    #[error("plain-text content cannot exceed 1MiB")]
    TextContentTooLarge,

    #[error("HTML content cannot be empty")]
    EmptyHtmlContent,

    #[error("HTML content cannot exceed 1MiB")]
    HtmlContentTooLarge,
}
