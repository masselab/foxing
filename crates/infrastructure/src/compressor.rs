use crate::archive::{entry_name, open_bounded_file, ArchiveLimits, DecompressionBudget};
use async_trait::async_trait;
use domain::{BookCompressor, DomainError};
use std::fs::{self, File};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub struct EpubCompressor;

impl EpubCompressor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for EpubCompressor {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BookCompressor for EpubCompressor {
    async fn write_compressed_copy(
        &self,
        source: &Path,
        destination: &Path,
    ) -> Result<u64, DomainError> {
        let source = source.to_path_buf();
        let destination = destination.to_path_buf();
        tokio::task::spawn_blocking(move || write_recompressed_copy(&source, &destination))
            .await
            .map_err(|e| DomainError::StorageError(format!("Compression task failed: {e}")))?
    }
}

fn write_recompressed_copy(source: &Path, destination: &Path) -> Result<u64, DomainError> {
    let mut archive = open_bounded_file(source, ArchiveLimits::EPUB)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            DomainError::StorageError(format!("Failed to create compression directory: {e}"))
        })?;
    }
    let output = File::create(destination).map_err(|e| {
        DomainError::StorageError(format!("Failed to create compressed temp file: {e}"))
    })?;
    let mut writer = ZipWriter::new(output);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut budget = DecompressionBudget::new(ArchiveLimits::EPUB);

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| {
            DomainError::ExtractionError(format!("Failed to read archive entry: {e}"))
        })?;
        let name = entry_name(&entry);
        let options = if name == "mimetype" { stored } else { deflated };
        writer
            .start_file(name, options)
            .map_err(|e| DomainError::StorageError(format!("Failed to write ZIP entry: {e}")))?;
        budget.copy_entry(&mut entry, &mut writer)?;
    }

    writer.finish().map_err(|e| {
        DomainError::StorageError(format!("Failed to finalize compressed ZIP: {e}"))
    })?;
    file_size(destination)
}

fn file_size(path: &Path) -> Result<u64, DomainError> {
    fs::metadata(path)
        .map(|meta| meta.len())
        .map_err(|e| DomainError::StorageError(format!("Failed to read '{}': {e}", path.display())))
}
