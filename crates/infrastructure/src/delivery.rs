use async_trait::async_trait;
use domain::{BookFormat, DeviceDeliveryService, DeviceDeliverySummary, DomainError};
use std::path::{Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

#[derive(Clone)]
pub struct LocalDeviceDeliveryService {
    spool_dir: PathBuf,
}

impl LocalDeviceDeliveryService {
    pub fn new(spool_dir: impl AsRef<Path>) -> Self {
        Self {
            spool_dir: spool_dir.as_ref().to_path_buf(),
        }
    }
}

#[async_trait]
impl DeviceDeliveryService for LocalDeviceDeliveryService {
    async fn send_book(
        &self,
        file_id: Uuid,
        recipient_email: &str,
        book_title: &str,
        format: BookFormat,
        file_bytes: &[u8],
    ) -> Result<DeviceDeliverySummary, DomainError> {
        if file_bytes.is_empty() {
            return Err(DomainError::ValidationError(
                "Cannot deliver empty book file".to_string(),
            ));
        }

        if !self.spool_dir.exists() {
            fs::create_dir_all(&self.spool_dir)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to create delivery spool: {e}")))?;
        }

        let delivery_id = Uuid::new_v4();
        let safe_filename = format!(
            "{}_{}.{}",
            delivery_id,
            book_title.replace(|c: char| !c.is_alphanumeric(), "_"),
            match format {
                BookFormat::Epub => "epub",
                BookFormat::Pdf => "pdf",
            }
        );
        let delivery_file_path = self.spool_dir.join(&safe_filename);

        fs::write(&delivery_file_path, file_bytes)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to write outgoing ebook: {e}")))?;

        let meta_filename = format!("{delivery_id}.json");
        let meta_path = self.spool_dir.join(&meta_filename);
        let meta_json = serde_json::json!({
            "delivery_id": delivery_id,
            "file_id": file_id,
            "recipient_email": recipient_email,
            "book_title": book_title,
            "format": format.to_string(),
            "bytes_sent": file_bytes.len(),
            "delivered_at": chrono::Utc::now().to_rfc3339(),
            "status": "delivered"
        });

        fs::write(&meta_path, meta_json.to_string())
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to write delivery metadata: {e}")))?;

        Ok(DeviceDeliverySummary {
            file_id,
            recipient_email: recipient_email.to_string(),
            book_title: book_title.to_string(),
            format,
            bytes_sent: file_bytes.len() as u64,
        })
    }
}
