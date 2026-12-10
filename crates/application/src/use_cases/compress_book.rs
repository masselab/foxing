use domain::{
    BookCompressor, BookFile, BookFileRepository, BookFormat, CompressionSummary, DomainError,
    FileFingerprint, FileStorage,
};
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
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })?;

        if book_file.format != BookFormat::Epub {
            return Err(DomainError::ValidationError(
                "Compression is currently only supported for EPUB archives".to_string(),
            ));
        }

        let compressed_copy_path = format!("tmp/{}.compressing.epub", Uuid::new_v4());
        let outcome = self
            .compress_through(&book_file, &compressed_copy_path)
            .await;
        if let Err(error) = self.file_storage.delete_file(&compressed_copy_path).await {
            tracing::warn!("Could not remove compression copy '{compressed_copy_path}': {error}");
        }
        outcome
    }

    async fn compress_through(
        &self,
        book_file: &BookFile,
        compressed_copy_path: &str,
    ) -> Result<CompressionSummary, DomainError> {
        let original = self.file_storage.fingerprint(&book_file.file_path).await?;
        let source = self.file_storage.get_local_path(&book_file.file_path)?;
        let destination = self.file_storage.get_local_path(compressed_copy_path)?;
        let compressed_size_bytes = self
            .compressor
            .write_compressed_copy(&source, &destination)
            .await?;
        if compressed_size_bytes >= original.size_bytes {
            return Ok(summary(
                book_file.id,
                original.size_bytes,
                original.size_bytes,
            ));
        }

        let compressed = self.file_storage.fingerprint(compressed_copy_path).await?;
        self.book_file_repo
            .update_content(book_file.id, &compressed)
            .await?;
        if let Err(replace_error) = self
            .file_storage
            .replace_file(compressed_copy_path, &book_file.file_path)
            .await
        {
            self.restore_recorded_content(book_file.id, &original).await;
            return Err(replace_error);
        }

        Ok(summary(
            book_file.id,
            original.size_bytes,
            compressed.size_bytes,
        ))
    }

    async fn restore_recorded_content(&self, file_id: Uuid, original: &FileFingerprint) {
        if let Err(error) = self.book_file_repo.update_content(file_id, original).await {
            tracing::error!(
                "Book file {file_id} kept its compressed size and digest although the file was not replaced: {error}"
            );
        }
    }
}

fn summary(
    file_id: Uuid,
    original_size_bytes: u64,
    compressed_size_bytes: u64,
) -> CompressionSummary {
    CompressionSummary {
        file_id,
        original_size_bytes,
        compressed_size_bytes,
        bytes_saved: original_size_bytes.saturating_sub(compressed_size_bytes),
    }
}
