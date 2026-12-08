use crate::http::flash::Flash;
use std::borrow::Cow;

/// Shown on the announcements list and details pages.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) enum AnnouncementFlash {
    DraftCreated,
    DraftSaved,
    DraftDeleted,
    AnnouncementPublished,
}

impl Flash for AnnouncementFlash {
    const SCOPE: &'static str = "admin.announcements";

    fn text(&self) -> Cow<'static, str> {
        match self {
            Self::DraftCreated => "Announcement draft created.".into(),
            Self::DraftSaved => "Announcement draft saved.".into(),
            Self::DraftDeleted => "Announcement draft deleted.".into(),
            Self::AnnouncementPublished => "Announcement published and delivery queued.".into(),
        }
    }
}
