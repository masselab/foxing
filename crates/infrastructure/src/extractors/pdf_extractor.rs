use async_trait::async_trait;
use domain::{BookFormat, DomainError, ExtractedMetadata, FormatExtractor};
use std::path::Path;

pub struct PdfExtractor;

impl PdfExtractor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for PdfExtractor {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl FormatExtractor for PdfExtractor {
    fn supported_format(&self) -> BookFormat {
        BookFormat::Pdf
    }

    async fn extract_from_path(&self, file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
        let file_stem = file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::ExtractionError(format!(
                    "Cannot extract title from invalid PDF filename: '{}'",
                    file_path.display()
                ))
            })?;

        let (author, title) = if let Some((a, t)) = file_stem.split_once(" - ") {
            let author_trimmed = a.trim();
            let title_trimmed = t.trim();
            if author_trimmed.is_empty() || title_trimmed.is_empty() {
                return Err(DomainError::ExtractionError(format!(
                    "PDF filename '{}' contains empty author or title segment",
                    file_stem
                )));
            }
            (author_trimmed.to_string(), title_trimmed.to_string())
        } else {
            return Err(DomainError::ExtractionError(format!(
                "PDF file '{}' must follow 'Author - Title.pdf' naming format or contain embedded metadata",
                file_stem
            )));
        };

        Ok(ExtractedMetadata {
            title,
            author,
            description: None,
            cover_image: None,
        })
    }
}
