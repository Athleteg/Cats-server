#[derive(serde::Deserialize)]
pub(crate) struct AnnouncementPath {
    announcement_id: uuid::Uuid,
}

impl AnnouncementPath {
    pub(crate) fn into_announcement_id(self) -> uuid::Uuid {
        self.announcement_id
    }
}
