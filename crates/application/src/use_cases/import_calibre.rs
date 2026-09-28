use domain::{CalibreImportReport, CalibreLibraryImporter, DomainError, ImportPathPolicy};
use std::path::Path;
use std::sync::Arc;

pub struct ImportCalibreUseCase {
    importer: Arc<dyn CalibreLibraryImporter>,
    path_policy: Arc<dyn ImportPathPolicy>,
}

impl ImportCalibreUseCase {
    pub fn new(
        importer: Arc<dyn CalibreLibraryImporter>,
        path_policy: Arc<dyn ImportPathPolicy>,
    ) -> Self {
        Self {
            importer,
            path_policy,
        }
    }

    pub async fn import_from_path(&self, library_path: &Path) -> Result<CalibreImportReport, DomainError> {
        let confined_path = self.path_policy.resolve(library_path)?;
        self.importer.import_from_path(&confined_path).await
    }

    pub async fn import_from_archive(&self, archive_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        self.importer.import_from_archive(archive_bytes).await
    }

    pub async fn import_from_db_file(&self, db_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        self.importer.import_from_db_file(db_bytes).await
    }
}
