use crate::entities::{BookFormat, SmtpConfig};
use crate::errors::DomainError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_DEVICE_DELIVERY_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDeliverySummary {
    pub file_id: Uuid,
    pub recipient_email: String,
    pub book_title: String,
    pub format: BookFormat,
    pub bytes_sent: u64,
}

#[async_trait]
pub trait DeviceDeliveryService: Send + Sync {
    async fn send_book(
        &self,
        file_id: Uuid,
        recipient_email: &str,
        book_title: &str,
        format: BookFormat,
        file_bytes: &[u8],
    ) -> Result<DeviceDeliverySummary, DomainError>;
}

#[async_trait]
pub trait SmtpTester: Send + Sync {
    async fn test_connection(
        &self,
        config: &SmtpConfig,
        test_recipient: &str,
    ) -> Result<(), DomainError>;
}
