#[derive(Debug)]
pub(crate) struct AnnouncementDeliveryJob {
    pub(super) delivery_id: i64,
    pub(super) announcement_id: uuid::Uuid,
}
