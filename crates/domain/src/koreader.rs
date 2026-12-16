use crate::errors::DomainError;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

pub const KOREADER_DOCUMENT_MAX_CHARS: usize = 128;
pub const KOREADER_PROGRESS_MAX_CHARS: usize = 4096;
pub const KOREADER_DEVICE_MAX_CHARS: usize = 128;
pub const KOREADER_DOCUMENTS_PER_USER: u32 = 20_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoreaderDocument(String);

impl KoreaderDocument {
    pub fn parse(raw: &str) -> Option<Self> {
        let servable = !raw.is_empty()
            && raw.len() <= KOREADER_DOCUMENT_MAX_CHARS
            && raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        servable.then(|| Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KoreaderProgress {
    pub user_id: Uuid,
    pub document: KoreaderDocument,
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub device_id: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl KoreaderProgress {
    pub fn new(
        user_id: Uuid,
        document: KoreaderDocument,
        progress: String,
        percentage: f64,
        device: String,
        device_id: Option<String>,
    ) -> Result<Self, DomainError> {
        if progress.is_empty() || progress.chars().count() > KOREADER_PROGRESS_MAX_CHARS {
            return Err(DomainError::ValidationError(format!(
                "A KOReader position has 1 to {KOREADER_PROGRESS_MAX_CHARS} characters"
            )));
        }
        if !(0.0..=1.0).contains(&percentage) {
            return Err(DomainError::ValidationError(
                "A KOReader percentage lies between 0 and 1".to_string(),
            ));
        }
        let device_fits =
            |name: &str| !name.is_empty() && name.chars().count() <= KOREADER_DEVICE_MAX_CHARS;
        if !device_fits(&device) || device_id.as_deref().is_some_and(|id| !device_fits(id)) {
            return Err(DomainError::ValidationError(format!(
                "A KOReader device name or id has 1 to {KOREADER_DEVICE_MAX_CHARS} characters"
            )));
        }
        Ok(Self {
            user_id,
            document,
            progress,
            percentage,
            device,
            device_id,
            updated_at: Utc::now(),
        })
    }
}

#[async_trait]
pub trait KoreaderProgressRepository: Send + Sync {
    async fn save_within_limit(
        &self,
        progress: &KoreaderProgress,
        documents_per_user: u32,
    ) -> Result<bool, DomainError>;
    async fn find(
        &self,
        user_id: Uuid,
        document: &KoreaderDocument,
    ) -> Result<Option<KoreaderProgress>, DomainError>;
}
