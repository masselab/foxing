use crate::DomainError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalibreImportReport {
    pub books_imported: usize,
    pub authors_imported: usize,
    pub files_imported: usize,
    pub books_skipped: usize,
    pub errors: Vec<String>,
}

#[async_trait]
pub trait CalibreLibraryImporter: Send + Sync {
    async fn import_from_path(&self, library_path: &Path) -> Result<CalibreImportReport, DomainError>;
    async fn import_from_archive(&self, archive_bytes: &[u8]) -> Result<CalibreImportReport, DomainError>;
    async fn import_from_db_file(&self, db_bytes: &[u8]) -> Result<CalibreImportReport, DomainError>;
}

pub trait ImportPathPolicy: Send + Sync {
    fn resolve(&self, requested: &Path) -> Result<std::path::PathBuf, DomainError>;
}
