use chrono::{DateTime, Utc};

pub(crate) struct DraftSummary {
    pub(crate) id: uuid::Uuid,
    pub(crate) title: String,
    pub(crate) ver: i16,
    pub(crate) updated_at: DateTime<Utc>,
}

pub(crate) struct PublishedSummary {
    pub(crate) id: uuid::Uuid,
    pub(crate) title: String,
    pub(crate) published_at: DateTime<Utc>,
}
