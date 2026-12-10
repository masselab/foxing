use domain::{
    ByteStream, CalibreImportReport, CalibreLibraryImporter, DomainError, FileStorage,
    ImportPathPolicy,
};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

pub struct ImportCalibreUseCase {
    importer: Arc<dyn CalibreLibraryImporter>,
    path_policy: Arc<dyn ImportPathPolicy>,
    file_storage: Arc<dyn FileStorage>,
}

impl ImportCalibreUseCase {
    pub fn new(
        importer: Arc<dyn CalibreLibraryImporter>,
        path_policy: Arc<dyn ImportPathPolicy>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            importer,
            path_policy,
            file_storage,
        }
    }

    pub async fn import_from_path(
        &self,
        library_path: &Path,
    ) -> Result<CalibreImportReport, DomainError> {
        let confined_path = self.path_policy.resolve(library_path)?;
        self.importer.import_from_path(&confined_path).await
    }

    pub async fn import_from_upload(
        &self,
        file_name: &str,
        upload: ByteStream<'_>,
    ) -> Result<CalibreImportReport, DomainError> {
        let upload_path = format!("tmp/calibre-import-{}.upload", Uuid::new_v4());
        let outcome = self
            .import_saved_upload(&upload_path, file_name, upload)
            .await;
        if let Err(error) = self.file_storage.delete_file(&upload_path).await {
            tracing::warn!("Could not remove Calibre upload '{upload_path}': {error}");
        }
        outcome
    }

    async fn import_saved_upload(
        &self,
        upload_path: &str,
        file_name: &str,
        upload: ByteStream<'_>,
    ) -> Result<CalibreImportReport, DomainError> {
        if self.file_storage.save_file(upload_path, upload).await? == 0 {
            return Err(DomainError::ValidationError(
                "Uploaded Calibre file is empty".to_string(),
            ));
        }
        let declared_archive = file_name.to_ascii_lowercase().ends_with(".zip");
        let local_path = self.file_storage.get_local_path(upload_path)?;
        self.importer
            .import_from_upload(&local_path, declared_archive)
            .await
    }
}
