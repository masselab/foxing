use crate::text::{single_line_text, spaces_for_control_characters};
use async_trait::async_trait;
use domain::{
    normalized_description, validated_title, BookFormat, ContributorName, DomainError,
    ExtractedContributor, ExtractedMetadata, FormatExtractor, MetadataExtractorService,
};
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
        self.extractors
            .insert(extractor.supported_format(), extractor);
    }
}

#[async_trait]
impl MetadataExtractorService for MetadataExtractorRegistry {
    async fn extract(
        &self,
        format: BookFormat,
        file_path: &Path,
    ) -> Result<ExtractedMetadata, DomainError> {
        let extractor = self
            .extractors
            .get(&format)
            .ok_or_else(|| DomainError::UnsupportedFormat(format.to_string()))?;

        let mut metadata = extractor.extract_from_path(file_path).await?;
        metadata.title =
            validated_title(&single_line_text(&metadata.title)).map_err(unusable_metadata)?;
        metadata.contributors = metadata
            .contributors
            .into_iter()
            .map(|contributor| {
                ContributorName::new(
                    &single_line_text(&contributor.name),
                    contributor
                        .sort_name
                        .as_deref()
                        .map(single_line_text)
                        .as_deref(),
                    contributor.role,
                )
                .map(|valid| ExtractedContributor {
                    name: valid.name,
                    sort_name: valid.sort_name,
                    role: valid.role,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(unusable_metadata)?;
        if metadata.contributors.is_empty() {
            return Err(DomainError::ExtractionError(
                "The book's embedded metadata names no author".to_string(),
            ));
        }
        metadata.description = normalized_description(
            metadata
                .description
                .map(|description| spaces_for_control_characters(&description)),
        )
        .map_err(unusable_metadata)?;
        Ok(metadata)
    }
}

pub(crate) fn unusable_metadata(error: DomainError) -> DomainError {
    match error {
        DomainError::ValidationError(reason) => DomainError::UnusableMetadata(format!(
            "The book's embedded metadata cannot be used: {reason}"
        )),
        DomainError::InvalidInput(problem) => DomainError::UnusableMetadata(format!(
            "The book's embedded metadata cannot be used: {problem}"
        )),
        other => other,
    }
}
