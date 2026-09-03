use domain::{
    AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, BookSummary,
    ByteStream, DomainError, FileStorage, MetadataExtractorService,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct UploadBookUseCase {
    author_repo: Arc<dyn AuthorRepository>,
    book_repo: Arc<dyn BookRepository>,
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    extractor_service: Arc<dyn MetadataExtractorService>,
}

impl UploadBookUseCase {
    pub fn new(
        author_repo: Arc<dyn AuthorRepository>,
        book_repo: Arc<dyn BookRepository>,
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        extractor_service: Arc<dyn MetadataExtractorService>,
    ) -> Self {
        Self {
            author_repo,
            book_repo,
            book_file_repo,
            file_storage,
            extractor_service,
        }
    }

    pub async fn execute(
        &self,
        format: BookFormat,
        stream: ByteStream<'_>,
    ) -> Result<BookSummary, DomainError> {
        let temp_filename = format!("tmp/{}.{}", Uuid::new_v4(), format.extension());

        let bytes_saved = self.file_storage.save_file(&temp_filename, stream).await?;
        if bytes_saved == 0 {
            let _ = self.file_storage.delete_file(&temp_filename).await;
            return Err(DomainError::ValidationError(
                "Uploaded file is empty (0 bytes)".to_string(),
            ));
        }

        let local_temp_path = self.file_storage.get_local_path(&temp_filename)?;
        let metadata = match self.extractor_service.extract(format, &local_temp_path).await {
            Ok(meta) => meta,
            Err(e) => {
                let _ = self.file_storage.delete_file(&temp_filename).await;
                return Err(e);
            }
        };

        let sanitized_author = match self.file_storage.sanitize_path_component(&metadata.author) {
            Ok(a) => a,
            Err(e) => {
                let _ = self.file_storage.delete_file(&temp_filename).await;
                return Err(e);
            }
        };

        let sanitized_title = match self.file_storage.sanitize_path_component(&metadata.title) {
            Ok(t) => t,
            Err(e) => {
                let _ = self.file_storage.delete_file(&temp_filename).await;
                return Err(e);
            }
        };

        let final_file_path = format!(
            "library/{sanitized_author}/{sanitized_title}/{sanitized_title}.{}",
            format.extension()
        );

        if let Err(e) = self.file_storage.move_file(&temp_filename, &final_file_path).await {
            let _ = self.file_storage.delete_file(&temp_filename).await;
            return Err(e);
        }

        let cover_path = if let Some(cover) = metadata.cover_image {
            let cover_rel_path = format!(
                "library/{sanitized_author}/{sanitized_title}/cover.{}",
                cover.extension
            );
            if self.file_storage.save_bytes(&cover_rel_path, &cover.data).await.is_ok() {
                Some(cover_rel_path)
            } else {
                None
            }
        } else {
            None
        };

        let author = self.author_repo.get_or_create(&metadata.author).await?;
        let book = Book::new(metadata.title, author.id, metadata.description, cover_path)?;
        self.book_repo.insert(&book).await?;

        let book_file = BookFile::new(book.id, format, final_file_path, bytes_saved)?;
        self.book_file_repo.insert(&book_file).await?;

        Ok(BookSummary {
            id: book.id,
            title: book.title,
            author_name: author.name,
            description: book.description,
            cover_path: book.cover_path,
            formats: vec![format],
            file_ids: vec![book_file.id],
            created_at: book.created_at,
        })
    }
}
