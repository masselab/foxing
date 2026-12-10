use domain::{
    BookFile, BookFileRepository, DomainError, FileStorage, StaticByteStream, StoredFile,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct DownloadBookUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

pub struct OpenedBookFile {
    pub book_file: BookFile,
    content: Box<dyn StoredFile>,
}

impl OpenedBookFile {
    pub fn size_bytes(&self) -> u64 {
        self.content.size_bytes()
    }

    pub async fn stream_all(self) -> Result<StaticByteStream, DomainError> {
        let size_bytes = self.size_bytes();
        self.content.into_stream(0, size_bytes).await
    }

    pub async fn stream_range(
        self,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let size_bytes = self.size_bytes();
        let within_file = start
            .checked_add(length)
            .is_some_and(|end| length > 0 && end <= size_bytes);
        if !within_file {
            return Err(DomainError::ValidationError(format!(
                "Byte range {start}+{length} is outside file of {size_bytes} bytes"
            )));
        }
        self.content.into_stream(start, length).await
    }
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

    pub async fn open(&self, file_id: Uuid) -> Result<OpenedBookFile, DomainError> {
        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })?;
        let content = self.file_storage.open_file(&book_file.file_path).await?;
        Ok(OpenedBookFile { book_file, content })
    }
}
