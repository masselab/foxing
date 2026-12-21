use crate::stored_bytes::read_whole;
use domain::{
    BookFileRepository, BookFormat, BookRepository, DeviceDeliveryService, DeviceDeliverySummary,
    DeviceRepository, DomainError, EmailAddress, FileStorage, MessageLocale, User, UserRole,
    MAX_DEVICE_DELIVERY_BYTES,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct SendBookToDeviceUseCase {
    book_repo: Arc<dyn BookRepository>,
    book_file_repo: Arc<dyn BookFileRepository>,
    device_repo: Arc<dyn DeviceRepository>,
    file_storage: Arc<dyn FileStorage>,
    delivery_service: Arc<dyn DeviceDeliveryService>,
}

#[derive(Debug, Clone)]
pub struct PlannedDelivery {
    pub file_id: Uuid,
    pub recipient: EmailAddress,
    pub size_bytes: u64,
    book_title: String,
    format: BookFormat,
    file_path: String,
}

impl SendBookToDeviceUseCase {
    pub fn new(
        book_repo: Arc<dyn BookRepository>,
        book_file_repo: Arc<dyn BookFileRepository>,
        device_repo: Arc<dyn DeviceRepository>,
        file_storage: Arc<dyn FileStorage>,
        delivery_service: Arc<dyn DeviceDeliveryService>,
    ) -> Self {
        Self {
            book_repo,
            book_file_repo,
            device_repo,
            file_storage,
            delivery_service,
        }
    }

    async fn ensure_sender_may_reach(
        &self,
        sender: &User,
        recipient: &EmailAddress,
    ) -> Result<(), DomainError> {
        if sender.role == UserRole::Admin {
            return Ok(());
        }
        let registered = self.device_repo.list_all().await?.iter().any(|device| {
            device
                .email
                .as_str()
                .eq_ignore_ascii_case(recipient.as_str())
        });
        if registered {
            Ok(())
        } else {
            Err(DomainError::AuthorizationError(
                "Members can only send books to a registered e-reader".to_string(),
            ))
        }
    }

    pub async fn plan(
        &self,
        file_id: Uuid,
        recipient_email: &str,
        sender: &User,
    ) -> Result<PlannedDelivery, DomainError> {
        let recipient = EmailAddress::parse(recipient_email)?;
        self.ensure_sender_may_reach(sender, &recipient).await?;
        self.delivery_service.ensure_ready().await?;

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

        Ok(PlannedDelivery {
            file_id,
            recipient,
            size_bytes: book_file.size_bytes,
            book_title: book.title,
            format: book_file.format,
            file_path: book_file.file_path,
        })
    }

    pub async fn send(
        &self,
        planned: PlannedDelivery,
        locale: MessageLocale,
    ) -> Result<DeviceDeliverySummary, DomainError> {
        let file_bytes = read_whole(
            self.file_storage.as_ref(),
            &planned.file_path,
            MAX_DEVICE_DELIVERY_BYTES,
            exceeds_delivery_limit,
        )
        .await?;

        self.delivery_service
            .send_book(
                planned.file_id,
                planned.recipient.as_str(),
                &planned.book_title,
                planned.format,
                file_bytes,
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
