use crate::archive::{open_verified_file, ArchiveLimits};
use crate::text::html_to_plain_text;
use async_trait::async_trait;
use domain::{
    BookFormat, DomainError, ExtractedCover, ExtractedMetadata,
    FormatExtractor,
};
use epub::doc::EpubDoc;
use std::path::Path;

pub struct EpubExtractor;

impl EpubExtractor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for EpubExtractor {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl FormatExtractor for EpubExtractor {
    fn supported_format(&self) -> BookFormat {
        BookFormat::Epub
    }

    async fn extract_from_path(&self, file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
        let path = file_path.to_path_buf();
        tokio::task::spawn_blocking(move || extract_epub_metadata(&path))
            .await
            .map_err(|e| DomainError::ExtractionError(format!("Metadata extraction task failed: {e}")))?
    }

}

fn extract_epub_metadata(file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
    open_verified_file(file_path, ArchiveLimits::EPUB)?;
    let mut doc = EpubDoc::new(file_path).map_err(|e| {
        DomainError::ExtractionError(format!("Failed to open EPUB archive: {e}"))
    })?;

    let title = doc
        .mdata("title")
        .map(|t| t.value.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            DomainError::ExtractionError(format!(
                "EPUB '{}' is missing mandatory 'title' metadata",
                file_path.display()
            ))
        })?;

    let author = doc
        .mdata("creator")
        .map(|a| a.value.trim().to_string())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| {
            DomainError::ExtractionError(format!(
                "EPUB '{}' is missing mandatory 'creator' (author) metadata",
                file_path.display()
            ))
        })?;

    let description = doc
        .mdata("description")
        .map(|d| html_to_plain_text(&d.value))
        .filter(|d| !d.is_empty());

    let cover_image = doc.get_cover().map(|(data, mime)| {
        let extension = match mime.as_str() {
            "image/png" => "png".to_string(),
            "image/webp" => "webp".to_string(),
            _ => "jpg".to_string(),
        };
        ExtractedCover {
            data,
            mime_type: mime,
            extension,
        }
    });

    Ok(ExtractedMetadata {
        title,
        author,
        description,
        cover_image,
    })
}
