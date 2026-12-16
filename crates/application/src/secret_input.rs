#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretInput {
    KeepStored,
    Replace(String),
}

impl SecretInput {
    pub fn from_submitted(raw: String) -> Self {
        if raw.is_empty() {
            Self::KeepStored
        } else {
            Self::Replace(raw)
        }
    }
}
