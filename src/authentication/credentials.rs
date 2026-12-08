use secrecy::SecretString;

pub(crate) struct Credentials {
    username: String,
    password: SecretString,
}

impl Credentials {
    pub(crate) fn new(username: &str, password: SecretString) -> Self {
        Self {
            username: username.to_owned(),
            password,
        }
    }
}

impl Credentials {
    pub(crate) fn username(&self) -> &str {
        &self.username
    }

    pub(crate) fn password(self) -> SecretString {
        self.password
    }
}
