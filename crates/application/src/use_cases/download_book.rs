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

    pub async fn describe(&self, file_id: Uuid) -> Result<BookFile, DomainError> {
        self.book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book file with ID '{file_id}' not found")))
    }

    pub async fn execute(&self, file_id: Uuid) -> Result<(BookFile, StaticByteStream), DomainError> {
        let book_file = self.describe(file_id).await?;
        let stream = self.file_storage.get_file_stream(&book_file.file_path).await?;
        Ok((book_file, stream))
    }

    pub async fn execute_range(
        &self,
        book_file: &BookFile,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let within_file = start
            .checked_add(length)
            .is_some_and(|end| length > 0 && end <= book_file.size_bytes);
        if !within_file {
            return Err(DomainError::ValidationError(format!(
                "Byte range {start}+{length} is outside file of {} bytes",
                book_file.size_bytes
            )));
        }
        self.file_storage
            .get_file_range_stream(&book_file.file_path, start, length)
            .await
    }
}
