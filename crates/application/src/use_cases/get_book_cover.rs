use domain::{BookRepository, DomainError, FileStorage, StaticByteStream};
use std::sync::Arc;
use uuid::Uuid;

pub struct GetBookCoverUseCase {
    book_repo: Arc<dyn BookRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl GetBookCoverUseCase {
    pub fn new(book_repo: Arc<dyn BookRepository>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            book_repo,
            file_storage,
        }
    }

    pub async fn execute(&self, book_id: Uuid) -> Result<(String, StaticByteStream), DomainError> {
        let book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;

        let cover_path = book
            .cover_path
            .ok_or_else(|| DomainError::NotFound("Book has no cover image".to_string()))?;

        let stream = self.file_storage.get_file_stream(&cover_path).await?;

        Ok((cover_path, stream))
    }
}
