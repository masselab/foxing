use async_trait::async_trait;
use domain::{BookCompressor, DomainError};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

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
        let original_metadata = fs::metadata(local_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to read book file: {e}")))?;
        let original_size = original_metadata.len();

        let input_file = File::open(local_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to open input book: {e}")))?;
        let mut archive = ZipArchive::new(input_file)
            .map_err(|e| DomainError::ExtractionError(format!("Invalid EPUB ZIP archive: {e}")))?;

        let temp_path = local_path.with_extension("tmp_compress");
        let output_file = File::create(&temp_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to create compressed temp file: {e}")))?;
        let mut writer = ZipWriter::new(output_file);

        let stored_options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated_options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| DomainError::ExtractionError(format!("Failed to read archive entry: {e}")))?;

            let name = file.name().to_string();
            let options = if name == "mimetype" {
                stored_options
            } else {
                deflated_options
            };

            writer
                .start_file(name, options)
                .map_err(|e| DomainError::StorageError(format!("Failed to write ZIP entry: {e}")))?;

            let mut buffer = Vec::new();
            file.read_to_end(&mut buffer)
                .map_err(|e| DomainError::StorageError(format!("Failed to copy ZIP content: {e}")))?;

            writer
                .write_all(&buffer)
                .map_err(|e| DomainError::StorageError(format!("Failed to flush ZIP content: {e}")))?;
        }

        writer
            .finish()
            .map_err(|e| DomainError::StorageError(format!("Failed to finalize compressed ZIP: {e}")))?;

        let compressed_metadata = fs::metadata(&temp_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to read compressed metadata: {e}")))?;
        let compressed_size = compressed_metadata.len();

        if compressed_size < original_size {
            fs::rename(&temp_path, local_path)
                .map_err(|e| DomainError::StorageError(format!("Failed to replace original with compressed file: {e}")))?;
            Ok((original_size, compressed_size))
        } else {
            let _ = fs::remove_file(&temp_path);
            Ok((original_size, original_size))
        }
    }
}
