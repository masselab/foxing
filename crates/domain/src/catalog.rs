use crate::classification::Classification;
use crate::contributors::ContributorList;
use crate::entities::{Book, BookFile, BookFormat};
use crate::errors::DomainError;
use crate::publication::Publication;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentDigest(String);

impl ContentDigest {
    pub fn from_hex(raw: impl Into<String>) -> Result<Self, DomainError> {
        let raw = raw.into();
        let is_sha256_hex = raw.len() == 64 && raw.chars().all(|c| c.is_ascii_hexdigit());
        if !is_sha256_hex {
            return Err(DomainError::ValidationError(format!(
                "Content digest must be 64 hexadecimal characters, got '{raw}'"
            )));
        }
        Ok(Self(raw.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFingerprint {
    pub digest: ContentDigest,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBookFile {
    pub format: BookFormat,
    pub file_path: String,
    pub size_bytes: u64,
    pub digest: ContentDigest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookRegistration {
    pub contributors: ContributorList,
    pub classification: Classification,
    pub publication: Publication,
    pub title: String,
    pub title_sort: Option<String>,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub added_at: Option<DateTime<Utc>>,
    pub files: Vec<NewBookFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredBook {
    pub book: Book,
    pub files: Vec<BookFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedBook {
    pub book_id: Uuid,
    pub cover_path: Option<String>,
    pub file_paths: Vec<String>,
    pub file_ids: Vec<Uuid>,
}

#[async_trait]
pub trait LibraryUnitOfWork: Send + Sync {
    async fn register_book(
        &self,
        registration: BookRegistration,
    ) -> Result<RegisteredBook, DomainError>;

    async fn revise_book(
        &self,
        book: Book,
        contributors: ContributorList,
        classification: Classification,
    ) -> Result<Book, DomainError>;

    async fn delete_book(&self, book_id: Uuid) -> Result<DeletedBook, DomainError>;
}
