use chrono::Utc;
use domain::{
    BookReadingStatus, BookRepository, DomainError, ReadingStatus, ReadingStatusRepository, User,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct TrackReadingStatusUseCase {
    statuses: Arc<dyn ReadingStatusRepository>,
    books: Arc<dyn BookRepository>,
}

impl TrackReadingStatusUseCase {
    pub fn new(statuses: Arc<dyn ReadingStatusRepository>, books: Arc<dyn BookRepository>) -> Self {
        Self { statuses, books }
    }

    pub async fn status(
        &self,
        reader: &User,
        book_id: Uuid,
    ) -> Result<Option<BookReadingStatus>, DomainError> {
        self.existing_book(book_id).await?;
        self.statuses.status(reader.id, book_id).await
    }

    pub async fn set(
        &self,
        reader: &User,
        book_id: Uuid,
        status: ReadingStatus,
    ) -> Result<BookReadingStatus, DomainError> {
        self.existing_book(book_id).await?;
        let entry = BookReadingStatus {
            user_id: reader.id,
            book_id,
            status,
            updated_at: Utc::now(),
        };
        self.statuses.save(&entry).await?;
        Ok(entry)
    }

    pub async fn clear(&self, reader: &User, book_id: Uuid) -> Result<(), DomainError> {
        self.existing_book(book_id).await?;
        self.statuses.clear(reader.id, book_id).await.map(|_| ())
    }

    async fn existing_book(&self, book_id: Uuid) -> Result<(), DomainError> {
        self.books
            .get_by_id(book_id)
            .await?
            .map(|_| ())
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))
    }
}
