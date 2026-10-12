use crate::errors::DomainError;
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::BoxStream;
use std::io;
use std::path::PathBuf;

pub type StaticByteStream = BoxStream<'static, Result<Bytes, io::Error>>;
pub type ByteStream<'a> = BoxStream<'a, Result<Bytes, io::Error>>;

#[async_trait]
pub trait StoredFile: Send {
    fn size_bytes(&self) -> u64;
    async fn into_stream(self: Box<Self>, start: u64, length: u64) -> Result<StaticByteStream, DomainError>;
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn save_file(&self, relative_path: &str, stream: ByteStream<'_>) -> Result<u64, DomainError>;
    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError>;
    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError>;
    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError>;
    async fn move_file(&self, from_relative_path: &str, to_relative_path: &str) -> Result<(), DomainError>;
    async fn replace_file(&self, from_relative_path: &str, to_relative_path: &str) -> Result<(), DomainError>;
    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError>;
    async fn fingerprint(&self, relative_path: &str) -> Result<crate::catalog::FileFingerprint, DomainError>;
    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError>;
    async fn remove_empty_directory(&self, relative_path: &str) -> Result<(), DomainError>;
    async fn prune_directory_if_empty(&self, relative_path: &str) -> Result<(), DomainError>;
    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError>;
    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError>;
}

pub const MAX_READER_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

pub fn ensure_reader_document_fits(document_name: &str, size_bytes: u64) -> Result<(), DomainError> {
    if size_bytes > MAX_READER_DOCUMENT_BYTES {
        return Err(DomainError::TooLarge(format!(
            "'{document_name}' holds more than {} MiB of text, which is above what the reader opens",
            MAX_READER_DOCUMENT_BYTES / (1024 * 1024)
        )));
    }
    Ok(())
}

pub fn is_reader_document_name(entry_name: &str) -> bool {
    std::path::Path::new(entry_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["html", "xhtml", "htm"]
                .iter()
                .any(|document| extension.eq_ignore_ascii_case(document))
        })
}

pub struct BookResource {
    pub mime: String,
    pub content: Box<dyn StoredFile>,
}

#[async_trait]
pub trait BookContentReader: Send + Sync {
    async fn read_chapter(&self, local_path: &std::path::Path, page_index: usize) -> Result<crate::entities::EpubChapter, DomainError>;
    async fn open_resource(&self, local_path: &std::path::Path, resource_path: &str) -> Result<BookResource, DomainError>;
}

#[async_trait]
pub trait BookCompressor: Send + Sync {
    async fn write_compressed_copy(
        &self,
        source: &std::path::Path,
        destination: &std::path::Path,
    ) -> Result<u64, DomainError>;
}

