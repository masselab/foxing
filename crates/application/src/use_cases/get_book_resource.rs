use domain::{
    BookContentReader, BookFileRepository, BookFormat, BookResource, DomainError, FileStorage,
    StoredEpub,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct GetBookResourceUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    content_reader: Arc<dyn BookContentReader>,
}

impl GetBookResourceUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        content_reader: Arc<dyn BookContentReader>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
            content_reader,
        }
    }

    pub async fn execute(
        &self,
        file_id: Uuid,
        resource_path: &str,
    ) -> Result<BookResource, DomainError> {
        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })?;

        if book_file.format != BookFormat::Epub {
            return Err(DomainError::ValidationError(
                "Resource extraction is only supported for EPUB format".to_string(),
            ));
        }

        let epub = StoredEpub {
            file_id,
            content_digest: self.book_file_repo.content_digest(file_id).await?,
            local_path: self.file_storage.get_local_path(&book_file.file_path)?,
        };
        self.content_reader
            .open_resource(&epub, resource_path)
            .await
    }
}
