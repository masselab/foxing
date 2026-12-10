use crate::stored_bytes::read_whole;
use domain::{
    BookFileRepository, BookRepository, DeviceDeliveryService, DeviceDeliverySummary, DomainError,
    EmailAddress, FileStorage, MessageLocale, MAX_DEVICE_DELIVERY_BYTES,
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
        locale: MessageLocale,
    ) -> Result<DeviceDeliverySummary, DomainError> {
        let recipient = EmailAddress::parse(recipient_email)?;

        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })?;

        if book_file.size_bytes > MAX_DEVICE_DELIVERY_BYTES {
            return Err(exceeds_delivery_limit(book_file.size_bytes));
        }

        let book = self
            .book_repo
            .get_by_id(book_file.book_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book with ID '{}' not found", book_file.book_id))
            })?;

        let file_bytes = read_whole(
            self.file_storage.as_ref(),
            &book_file.file_path,
            MAX_DEVICE_DELIVERY_BYTES,
            exceeds_delivery_limit,
        )
        .await?;

        self.delivery_service
            .send_book(
                file_id,
                recipient.as_str(),
                &book.title,
                book_file.format,
                &file_bytes,
                locale,
            )
            .await
    }
}

fn exceeds_delivery_limit(size_bytes: u64) -> DomainError {
    DomainError::ValidationError(format!(
        "Ebook file exceeds maximum email size limit of 50MB (actual: {} MB)",
        size_bytes / (1024 * 1024)
    ))
}
