use domain::{BookCompressor, BookFileRepository, BookFormat, CompressionSummary, DomainError, FileStorage};
use std::sync::Arc;
use uuid::Uuid;

pub struct CompressBookUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    compressor: Arc<dyn BookCompressor>,
}

impl CompressBookUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        compressor: Arc<dyn BookCompressor>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
            compressor,
        }
    }

    pub async fn execute(&self, file_id: Uuid) -> Result<CompressionSummary, DomainError> {
        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book file with ID '{file_id}' not found")))?;

        if book_file.format != BookFormat::Epub {
            return Err(DomainError::ValidationError(
                "Compression is currently only supported for EPUB archives".to_string(),
            ));
        }

        let local_path = self.file_storage.get_local_path(&book_file.file_path)?;
        let (original_size_bytes, compressed_size_bytes) = self.compressor.compress_book(&local_path).await?;

        if compressed_size_bytes < original_size_bytes {
            self.book_file_repo
                .update_size(book_file.id, compressed_size_bytes)
                .await?;
        }

        let bytes_saved = original_size_bytes.saturating_sub(compressed_size_bytes);

        Ok(CompressionSummary {
            file_id,
            original_size_bytes,
            compressed_size_bytes,
            bytes_saved,
        })
    }
}
