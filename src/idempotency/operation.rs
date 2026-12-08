const OPERATION_KEY_TOTAL_BYTES_SIZE: usize = 100;

pub(crate) struct OperationKey(&'static str);

impl OperationKey {
    pub(crate) const fn from_static(value: &'static str) -> Self {
        assert!(!value.is_empty());
        assert!(value.len() <= OPERATION_KEY_TOTAL_BYTES_SIZE);

        Self(value)
    }
}

impl OperationKey {
    /// `'static` (unlike `as_ref`), so callers can keep the name for logging
    /// after the key itself has been moved.
    pub(crate) const fn as_str(&self) -> &'static str {
        self.0
    }
}

impl AsRef<str> for OperationKey {
    fn as_ref(&self) -> &str {
        self.0
    }
}
