use crate::archive::{open_bounded_file, ArchiveLimits, DecompressionBudget};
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
    async fn compress_book(&self, local_path: &Path) -> Result<(u64, u64), DomainError> {
        let path = local_path.to_path_buf();
        tokio::task::spawn_blocking(move || compress_in_place(&path))
            .await
            .map_err(|e| DomainError::StorageError(format!("Compression task failed: {e}")))?
    }
}

fn compress_in_place(local_path: &Path) -> Result<(u64, u64), DomainError> {
    let original_size = file_size(local_path)?;
    let temp_path = local_path.with_extension("tmp_compress");
    let outcome = write_recompressed_copy(local_path, &temp_path).and_then(|compressed_size| {
        if compressed_size < original_size {
            fs::rename(&temp_path, local_path).map_err(|e| {
                DomainError::StorageError(format!(
                    "Failed to replace original with compressed file: {e}"
                ))
            })?;
            Ok((original_size, compressed_size))
        } else {
            Ok((original_size, original_size))
        }
    });
    discard_temp_file(&temp_path);
    outcome
}

fn write_recompressed_copy(source: &Path, destination: &Path) -> Result<u64, DomainError> {
    let mut archive = open_bounded_file(source, ArchiveLimits::EPUB)?;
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
        let name = entry.name().to_string();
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

fn discard_temp_file(path: &Path) {
    if path.exists() {
        if let Err(error) = fs::remove_file(path) {
            tracing::warn!(
                "Could not remove compression temp file '{}': {error}",
                path.display()
            );
        }
    }
}
