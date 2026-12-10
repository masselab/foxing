use domain::{BookFile, BookFileRepository, DomainError, FileStorage};
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DigestBackfillReport {
    pub recorded: usize,
    pub duplicates: usize,
    pub unreadable: usize,
}

pub struct BackfillContentDigestsUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl BackfillContentDigestsUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
        }
    }

    pub async fn execute(&self) -> Result<DigestBackfillReport, DomainError> {
        let mut report = DigestBackfillReport::default();
        for file in self.book_file_repo.list_without_digest().await? {
            self.backfill(&file, &mut report).await?;
        }
        Ok(report)
    }

    async fn backfill(
        &self,
        file: &BookFile,
        report: &mut DigestBackfillReport,
    ) -> Result<(), DomainError> {
        let fingerprint = match self.file_storage.fingerprint(&file.file_path).await {
            Ok(fingerprint) => fingerprint,
            Err(error) => {
                tracing::warn!(
                    "Cannot fingerprint '{}' to record its digest: {error}",
                    file.file_path
                );
                report.unreadable += 1;
                return Ok(());
            }
        };
        match self
            .book_file_repo
            .record_missing_digest(file.id, &fingerprint.digest)
            .await
        {
            Ok(()) => {
                report.recorded += 1;
                Ok(())
            }
            Err(DomainError::Conflict(_)) => {
                match self.book_file_repo.find_by_digest(&fingerprint.digest).await? {
                    Some(original) => tracing::warn!(
                        "'{}' has the same content as '{}'; its digest stays unrecorded",
                        file.file_path,
                        original.file_path
                    ),
                    None => tracing::warn!(
                        "'{}' conflicts with a digest recorded meanwhile; its digest stays unrecorded",
                        file.file_path
                    ),
                }
                report.duplicates += 1;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}
