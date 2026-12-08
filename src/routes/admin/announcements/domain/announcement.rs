use chrono::{DateTime, Utc};

pub(crate) struct Announcement {
    pub(crate) id: uuid::Uuid,
    pub(crate) title: String,
    pub(crate) text_content: String,
    pub(crate) html_content: String,
    pub(crate) ver: i16,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) updated_at: DateTime<Utc>,
    pub(crate) published_at: Option<DateTime<Utc>>,
}
