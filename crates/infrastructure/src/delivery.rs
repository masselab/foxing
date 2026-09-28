use async_trait::async_trait;
use domain::{
    BookFormat, DeviceDeliveryService, DeviceDeliverySummary, DomainError, SmtpConfig,
    SmtpConfigRepository, SmtpEncryption, SmtpTester,
};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

#[async_trait]
impl SmtpTester for LocalDeviceDeliveryService {
    async fn test_connection(
        &self,
        _config: &SmtpConfig,
        _test_recipient: &str,
    ) -> Result<(), DomainError> {
        Ok(())
    }
}

pub fn build_smtp_transport(
    config: &SmtpConfig,
) -> Result<AsyncSmtpTransport<Tokio1Executor>, DomainError> {
    let credentials = Credentials::new(config.username.clone(), config.password.clone());

    let transport = match config.encryption {
        SmtpEncryption::StartTls => {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host)
                .map_err(|e| DomainError::DeliveryError(format!("SMTP relay error: {e}")))?
                .port(config.port)
                .credentials(credentials)
                .build()
        }
        SmtpEncryption::Tls => {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)
                .map_err(|e| DomainError::DeliveryError(format!("SMTP relay error: {e}")))?
                .port(config.port)
                .credentials(credentials)
                .build()
        }
        SmtpEncryption::None => {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host)
                .port(config.port)
                .credentials(credentials)
                .build()
        }
    };

    Ok(transport)
}

pub fn build_email_message(
    config: &SmtpConfig,
    recipient_email: &str,
    book_title: &str,
    format: BookFormat,
    file_bytes: &[u8],
) -> Result<Message, DomainError> {
    let sender_str = if let Some(name) = &config.sender_name {
        format!("{name} <{}>", config.sender_email)
    } else {
        config.sender_email.to_string()
    };

    let from_mailbox = sender_str
        .parse::<Mailbox>()
        .map_err(|e| DomainError::ValidationError(format!("Invalid sender email format: {e}")))?;

    let to_mailbox = recipient_email
        .parse::<Mailbox>()
        .map_err(|e| DomainError::ValidationError(format!("Invalid recipient email format: {e}")))?;

    let safe_title = book_title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();

    let (ext, mime_str) = match format {
        BookFormat::Epub => ("epub", "application/epub+zip"),
        BookFormat::Pdf => ("pdf", "application/pdf"),
    };

    let filename = format!("{safe_title}.{ext}");
    let content_type = ContentType::parse(mime_str)
        .map_err(|e| DomainError::DeliveryError(format!("Invalid MIME type: {e}")))?;

    let attachment = Attachment::new(filename).body(file_bytes.to_vec(), content_type);

    let message = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(format!("Ebook: {book_title}"))
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(format!(
                    "Veuillez trouver ci-joint l'ebook '{book_title}' envoyé depuis Calibre Rust."
                )))
                .singlepart(attachment),
        )
        .map_err(|e| DomainError::DeliveryError(format!("Failed to build email message: {e}")))?;

    Ok(message)
}

pub async fn test_smtp_connection(
    config: &SmtpConfig,
    test_recipient: &str,
) -> Result<(), DomainError> {
    let transport = build_smtp_transport(config)?;

    let sender_str = if let Some(name) = &config.sender_name {
        format!("{name} <{}>", config.sender_email)
    } else {
        config.sender_email.to_string()
    };

    let from_mailbox = sender_str
        .parse::<Mailbox>()
        .map_err(|e| DomainError::ValidationError(format!("Invalid sender email format: {e}")))?;

    let to_mailbox = test_recipient
        .parse::<Mailbox>()
        .map_err(|e| DomainError::ValidationError(format!("Invalid test recipient format: {e}")))?;

    let message = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject("Test de configuration SMTP - Calibre Rust")
        .singlepart(SinglePart::plain(
            "Félicitations ! La connexion SMTP et l'envoi d'e-mails depuis votre serveur Calibre Rust fonctionnent avec succès.".to_string(),
        ))
        .map_err(|e| DomainError::DeliveryError(format!("Failed to build test email message: {e}")))?;

    transport
        .send(message)
        .await
        .map_err(|e| DomainError::DeliveryError(format!("SMTP test failed: {e}")))?;

    Ok(())
}

#[derive(Clone)]
pub struct SmtpDeviceDeliveryService {
    smtp_repo: Arc<dyn SmtpConfigRepository>,
    fallback_delivery: Option<Arc<dyn DeviceDeliveryService>>,
}

impl SmtpDeviceDeliveryService {
    pub fn new(
        smtp_repo: Arc<dyn SmtpConfigRepository>,
        fallback_delivery: Option<Arc<dyn DeviceDeliveryService>>,
    ) -> Self {
        Self {
            smtp_repo,
            fallback_delivery,
        }
    }
}

#[async_trait]
impl DeviceDeliveryService for SmtpDeviceDeliveryService {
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

        let maybe_config = self.smtp_repo.get_config().await?;
        match maybe_config {
            Some(config) => {
                let max_size = 50 * 1024 * 1024;
                if file_bytes.len() > max_size {
                    return Err(DomainError::ValidationError(format!(
                        "Ebook file exceeds maximum email size limit of 50MB (actual: {} MB)",
                        file_bytes.len() / (1024 * 1024)
                    )));
                }

                let transport = build_smtp_transport(&config)?;
                let message =
                    build_email_message(&config, recipient_email, book_title, format, file_bytes)?;

                transport
                    .send(message)
                    .await
                    .map_err(|e| DomainError::DeliveryError(format!("SMTP delivery failed: {e}")))?;

                Ok(DeviceDeliverySummary {
                    file_id,
                    recipient_email: recipient_email.to_string(),
                    book_title: book_title.to_string(),
                    format,
                    bytes_sent: file_bytes.len() as u64,
                })
            }
            None => {
                if let Some(ref fallback) = self.fallback_delivery {
                    fallback
                        .send_book(file_id, recipient_email, book_title, format, file_bytes)
                        .await
                } else {
                    Err(DomainError::ValidationError(
                        "Aucun serveur SMTP n'est configuré. Veuillez renseigner vos identifiants SMTP dans les Paramètres pour envoyer des ebooks.".to_string(),
                    ))
                }
            }
        }
    }
}

#[async_trait]
impl SmtpTester for SmtpDeviceDeliveryService {
    async fn test_connection(
        &self,
        config: &SmtpConfig,
        test_recipient: &str,
    ) -> Result<(), DomainError> {
        test_smtp_connection(config, test_recipient).await
    }
}
