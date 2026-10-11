use domain::{
    EmailAddress,
    BookFileRepository, BookRepository, DeviceDeliveryService, DeviceDeliverySummary, DomainError,
    FileStorage, MAX_DEVICE_DELIVERY_BYTES,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct SendBookToDeviceUseCase {
    book_repo: Arc<dyn BookRepository>,
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    delivery_service: Arc<dyn DeviceDeliveryService>,
}

impl SendBookToDeviceUseCase {
    pub fn new(
        book_repo: Arc<dyn BookRepository>,
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        delivery_service: Arc<dyn DeviceDeliveryService>,
    ) -> Self {
        Self {
            book_repo,
            book_file_repo,
            file_storage,
            delivery_service,
        }
    }

    pub async fn execute(
        &self,
        file_id: Uuid,
        recipient_email: &str,
    ) -> Result<DeviceDeliverySummary, DomainError> {
        let recipient = EmailAddress::parse(recipient_email)?;

        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book file with ID '{file_id}' not found")))?;

        if book_file.size_bytes > MAX_DEVICE_DELIVERY_BYTES {
            return Err(DomainError::ValidationError(format!(
                "Ebook file exceeds maximum email size limit of 50MB (actual: {} MB)",
                book_file.size_bytes / (1024 * 1024)
            )));
        }

        let book = self
            .book_repo
            .get_by_id(book_file.book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book with ID '{}' not found", book_file.book_id)))?;

        let local_path = self.file_storage.get_local_path(&book_file.file_path)?;
        let file_bytes = tokio::fs::read(&local_path)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to read book file from disk: {e}")))?;

        self.delivery_service
            .send_book(
                file_id,
                recipient.as_str(),
                &book.title,
                book_file.format,
                &file_bytes,
            )
            .await
    }
}
