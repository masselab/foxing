use domain::{BookFile, BookFileRepository, DomainError, FileStorage, StaticByteStream};
use std::sync::Arc;
use uuid::Uuid;

pub struct DownloadBookUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl DownloadBookUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
        }
    }

    pub async fn execute(&self, file_id: Uuid) -> Result<(BookFile, StaticByteStream), DomainError> {
        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book file with ID '{file_id}' not found")))?;

        let stream = self.file_storage.get_file_stream(&book_file.file_path).await?;

        Ok((book_file, stream))
    }
}
