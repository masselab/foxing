use crate::errors::DomainError;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingStatus {
    WantToRead,
    Reading,
    Read,
    Abandoned,
}

impl ReadingStatus {
    pub const ALL: [Self; 4] = [Self::WantToRead, Self::Reading, Self::Read, Self::Abandoned];

    pub fn code(self) -> &'static str {
        match self {
            Self::WantToRead => "want_to_read",
            Self::Reading => "reading",
            Self::Read => "read",
            Self::Abandoned => "abandoned",
        }
    }

    pub fn from_code(code: &str) -> Result<Self, DomainError> {
        Self::ALL
            .into_iter()
            .find(|status| status.code() == code)
            .ok_or_else(|| DomainError::ValidationError(format!("Unknown reading status '{code}'")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookReadingStatus {
    pub user_id: Uuid,
    pub book_id: Uuid,
    pub status: ReadingStatus,
    pub updated_at: DateTime<Utc>,
}

#[async_trait]
pub trait ReadingStatusRepository: Send + Sync {
    async fn status(
        &self,
        user_id: Uuid,
        book_id: Uuid,
    ) -> Result<Option<BookReadingStatus>, DomainError>;
    async fn save(&self, status: &BookReadingStatus) -> Result<(), DomainError>;
    async fn clear(&self, user_id: Uuid, book_id: Uuid) -> Result<bool, DomainError>;
    async fn start_reading_file(
        &self,
        user_id: Uuid,
        file_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError>;
}
