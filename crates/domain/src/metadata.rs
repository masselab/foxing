use crate::entities::BookFormat;
use crate::errors::DomainError;
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub title: String,
    pub author: String,
    pub description: Option<String>,
    pub cover_image: Option<ExtractedCover>,
}

#[derive(Debug, Clone)]
pub struct ExtractedCover {
    pub data: Vec<u8>,
    pub mime_type: String,
    pub extension: String,
}

#[async_trait]
pub trait FormatExtractor: Send + Sync {
    fn supported_format(&self) -> BookFormat;
    async fn extract_from_path(
        &self,
        file_path: &std::path::Path,
    ) -> Result<ExtractedMetadata, DomainError>;
}

#[async_trait]
pub trait MetadataExtractorService: Send + Sync {
    async fn extract(
        &self,
        format: BookFormat,
        file_path: &std::path::Path,
    ) -> Result<ExtractedMetadata, DomainError>;
}
