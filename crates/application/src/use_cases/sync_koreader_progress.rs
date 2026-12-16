use domain::{
    DomainError, KoreaderDocument, KoreaderProgress, KoreaderProgressRepository, User,
    KOREADER_DOCUMENTS_PER_USER,
};
use std::sync::Arc;

pub struct KoreaderProgressUpdate {
    pub document: KoreaderDocument,
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub device_id: Option<String>,
}

pub struct SyncKoreaderProgressUseCase {
    progress: Arc<dyn KoreaderProgressRepository>,
}

impl SyncKoreaderProgressUseCase {
    pub fn new(progress: Arc<dyn KoreaderProgressRepository>) -> Self {
        Self { progress }
    }

    pub async fn push(
        &self,
        reader: &User,
        update: KoreaderProgressUpdate,
    ) -> Result<KoreaderProgress, DomainError> {
        let progress = KoreaderProgress::new(
            reader.id,
            update.document,
            update.progress,
            update.percentage,
            update.device,
            update.device_id,
        )?;
        if !self
            .progress
            .save_within_limit(&progress, KOREADER_DOCUMENTS_PER_USER)
            .await?
        {
            return Err(DomainError::Conflict(format!(
                "An account keeps the KOReader position of at most {KOREADER_DOCUMENTS_PER_USER} documents"
            )));
        }
        Ok(progress)
    }

    pub async fn pull(
        &self,
        reader: &User,
        document: &KoreaderDocument,
    ) -> Result<Option<KoreaderProgress>, DomainError> {
        self.progress.find(reader.id, document).await
    }
}
