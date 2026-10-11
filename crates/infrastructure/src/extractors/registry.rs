use crate::text::{single_line_text, spaces_for_control_characters};
use async_trait::async_trait;
use domain::{BookFormat, DomainError, ExtractedMetadata, FormatExtractor, MetadataExtractorService};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct MetadataExtractorRegistry {
    extractors: HashMap<BookFormat, Arc<dyn FormatExtractor>>,
}

impl MetadataExtractorRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, extractor: Arc<dyn FormatExtractor>) {
        self.extractors.insert(extractor.supported_format(), extractor);
    }
}

#[async_trait]
impl MetadataExtractorService for MetadataExtractorRegistry {
    async fn extract(&self, format: BookFormat, file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
        let extractor = self.extractors.get(&format).ok_or_else(|| {
            DomainError::UnsupportedFormat(format.to_string())
        })?;

        let mut metadata = extractor.extract_from_path(file_path).await?;
        metadata.title = single_line_text(&metadata.title);
        metadata.author = single_line_text(&metadata.author);
        metadata.description = metadata
            .description
            .map(|description| spaces_for_control_characters(&description));
        Ok(metadata)
    }
}
