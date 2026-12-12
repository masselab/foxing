use crate::contributors::ContributorRole;
use crate::entities::BookFormat;
use crate::errors::DomainError;
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub title: String,
    pub contributors: Vec<ExtractedContributor>,
    pub series: Option<ExtractedSeries>,
    pub tags: Vec<String>,
    pub title_sort: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub languages: Vec<String>,
    pub identifiers: Vec<(String, String)>,
    pub description: Option<String>,
    pub cover_image: Option<ExtractedCover>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedContributor {
    pub name: String,
    pub sort_name: Option<String>,
    pub role: ContributorRole,
}

impl ExtractedContributor {
    pub fn author(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sort_name: None,
            role: ContributorRole::Author,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedSeries {
    pub name: String,
    pub index: Option<f64>,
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
