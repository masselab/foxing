use domain::{CalibreImportReport, CalibreLibraryImporter, DomainError};
use std::path::Path;
use std::sync::Arc;

pub struct ImportCalibreUseCase {
    importer: Arc<dyn CalibreLibraryImporter>,
}

impl ImportCalibreUseCase {
    pub fn new(importer: Arc<dyn CalibreLibraryImporter>) -> Self {
        Self { importer }
    }

    pub async fn import_from_path(&self, library_path: &Path) -> Result<CalibreImportReport, DomainError> {
        self.importer.import_from_path(library_path).await
    }

    pub async fn import_from_archive(&self, archive_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        self.importer.import_from_archive(archive_bytes).await
    }

    pub async fn import_from_db_file(&self, db_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        self.importer.import_from_db_file(db_bytes).await
    }
}
