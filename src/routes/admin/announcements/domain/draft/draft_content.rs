use super::draft_validation_error::DraftValidationError;

const MAX_TITLE_BYTES_SIZE: usize = 512;
const MAX_BODY_BYTES_SIZE: usize = 1024 * 1024; // 1MiB

pub(crate) struct DraftContent {
    title: String,
    text_content: String,
    html_content: String,
}

impl DraftContent {
    pub(crate) fn parse(
        title: String,
        text_content: String,
        html_content: String,
    ) -> Result<Self, DraftValidationError> {
        let title = title.trim().to_owned();

        if title.is_empty() {
            return Err(DraftValidationError::EmptyTitle);
        }

        if title.len() > MAX_TITLE_BYTES_SIZE {
            return Err(DraftValidationError::TitleTooLarge);
        }

        if text_content.trim().is_empty() {
            return Err(DraftValidationError::EmptyTextContent);
        }

        if text_content.len() > MAX_BODY_BYTES_SIZE {
            return Err(DraftValidationError::TextContentTooLarge);
        }

        if html_content.trim().is_empty() {
            return Err(DraftValidationError::EmptyHtmlContent);
        }

        if html_content.len() > MAX_BODY_BYTES_SIZE {
            return Err(DraftValidationError::HtmlContentTooLarge);
        }

        Ok(Self {
            title,
            text_content,
            html_content,
        })
    }
}

impl DraftContent {
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn text_content(&self) -> &str {
        &self.text_content
    }

    pub(crate) fn html_content(&self) -> &str {
        &self.html_content
    }
}
