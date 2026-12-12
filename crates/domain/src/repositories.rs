use crate::catalog::{ContentDigest, FileFingerprint};
use crate::contributors::Author;
use crate::entities::{
    Book, BookFile, BookFormat, BookPage, BookSortOrder, BookSummary, Device, PageRequest,
    SmtpConfig, User, UserRole,
};
use crate::errors::DomainError;
use async_trait::async_trait;
use uuid::Uuid;

#[async_trait]
pub trait AuthorRepository: Send + Sync {
    async fn get_or_create(&self, name: &str) -> Result<Author, DomainError>;
    async fn find_by_name(&self, name: &str) -> Result<Option<Author>, DomainError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Option<Author>, DomainError>;
    async fn list_all(&self) -> Result<Vec<Author>, DomainError>;
}

#[async_trait]
pub trait BookRepository: Send + Sync {
    async fn insert(&self, book: &Book) -> Result<(), DomainError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Option<Book>, DomainError>;
    async fn list_summaries(&self) -> Result<Vec<BookSummary>, DomainError>;
    async fn search(&self, query: &str) -> Result<Vec<BookSummary>, DomainError>;
    async fn search_with_filter(
        &self,
        query: Option<&str>,
        format: Option<BookFormat>,
        sort: BookSortOrder,
    ) -> Result<Vec<BookSummary>, DomainError>;
    async fn search_page(
        &self,
        query: Option<&str>,
        format: Option<BookFormat>,
        sort: BookSortOrder,
        page: PageRequest,
    ) -> Result<BookPage, DomainError>;
    async fn find_summary_by_file_id(
        &self,
        file_id: Uuid,
    ) -> Result<Option<BookSummary>, DomainError>;
    async fn update(&self, book: &Book) -> Result<(), DomainError>;
    async fn delete(&self, id: Uuid) -> Result<(), DomainError>;
    async fn find_by_title_and_byline(
        &self,
        title: &str,
        byline: &str,
    ) -> Result<Option<Book>, DomainError>;
}

#[async_trait]
pub trait BookFileRepository: Send + Sync {
    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError>;
    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError>;
    async fn find_by_digest(&self, digest: &ContentDigest)
        -> Result<Option<BookFile>, DomainError>;
    async fn content_digest(&self, id: Uuid) -> Result<Option<ContentDigest>, DomainError>;
    async fn update_content(&self, id: Uuid, content: &FileFingerprint) -> Result<(), DomainError>;
    async fn list_without_digest(&self) -> Result<Vec<BookFile>, DomainError>;
    async fn record_missing_digest(
        &self,
        id: Uuid,
        digest: &ContentDigest,
    ) -> Result<(), DomainError>;
    async fn delete(&self, id: Uuid) -> Result<(), DomainError>;
}

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn save(&self, user: &User) -> Result<(), DomainError>;
    async fn insert_if_no_users(&self, user: &User) -> Result<bool, DomainError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Option<User>, DomainError>;
    async fn get_by_username(&self, username: &str) -> Result<Option<User>, DomainError>;
    async fn list_all(&self) -> Result<Vec<User>, DomainError>;
    async fn count(&self) -> Result<usize, DomainError>;
    async fn update_password_hash(
        &self,
        id: Uuid,
        password_hash: &str,
    ) -> Result<bool, DomainError>;
    async fn update_role_keeping_an_admin(
        &self,
        id: Uuid,
        role: UserRole,
    ) -> Result<bool, DomainError>;
    async fn delete_keeping_an_admin(&self, id: Uuid) -> Result<bool, DomainError>;
}

#[async_trait]
pub trait DeviceRepository: Send + Sync {
    async fn list_all(&self) -> Result<Vec<Device>, DomainError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Option<Device>, DomainError>;
    async fn insert(&self, device: &Device) -> Result<(), DomainError>;
    async fn delete(&self, id: Uuid) -> Result<bool, DomainError>;
}

#[async_trait]
pub trait SmtpConfigRepository: Send + Sync {
    async fn get_config(&self) -> Result<Option<SmtpConfig>, DomainError>;
    async fn save_config(&self, config: &SmtpConfig) -> Result<(), DomainError>;
}
