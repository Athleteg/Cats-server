pub(crate) fn csrf_create_scope() -> &'static str {
    "admin.announcements.create"
}

pub(crate) fn csrf_edit_scope(id: uuid::Uuid) -> String {
    format!("admin.announcements.{id}.edit")
}

pub(crate) fn csrf_publish_scope(id: uuid::Uuid) -> String {
    format!("admin.announcements.{id}.publish")
}

pub(crate) fn csrf_delete_scope(id: uuid::Uuid) -> String {
    format!("admin.announcements.{id}.delete")
}
