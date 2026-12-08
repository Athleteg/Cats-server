#[derive(Clone)]
pub(crate) struct AuthorisedAdmin {
    id: uuid::Uuid,
    username: String,
    session_epoch: i32,
}

impl AuthorisedAdmin {
    pub(super) fn new(id: uuid::Uuid, username: &str, session_epoch: i32) -> Self {
        Self {
            id,
            username: username.to_string(),
            session_epoch,
        }
    }
}

impl AuthorisedAdmin {
    pub(crate) fn id(&self) -> uuid::Uuid {
        self.id
    }

    pub(crate) fn username(&self) -> &str {
        &self.username
    }

    pub(crate) fn session_epoch(&self) -> i32 {
        self.session_epoch
    }
}
