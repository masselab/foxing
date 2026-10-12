use crate::epub_package::open_epub_package;
use crate::reader::oversized_document_in;
use crate::text::html_to_plain_text;
use async_trait::async_trait;
use domain::{
    BookFormat, DomainError, ExtractedCover, ExtractedMetadata,
    FormatExtractor, MAX_READER_DOCUMENT_BYTES,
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
    let (mut archive, package) = open_epub_package(file_path)?;
    if let Some(document) = oversized_document_in(&mut archive, &package) {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB document '{}' holds {} bytes of text; the reader opens documents up to {} MiB, so this book cannot be added",
            document.entry_name,
            document.size_bytes,
            MAX_READER_DOCUMENT_BYTES / (1024 * 1024)
        )));
    }
    drop(archive);
    let mut doc = EpubDoc::new(file_path).map_err(|e| {
        DomainError::ExtractionError(format!("Failed to open EPUB archive: {e}"))
    })?;

    let title = doc
        .mdata("title")
        .map(|t| t.value.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            DomainError::ExtractionError("The EPUB is missing its mandatory 'title' metadata".to_string())
        })?;

    let author = doc
        .mdata("creator")
        .map(|a| a.value.trim().to_string())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| {
            DomainError::ExtractionError("The EPUB is missing its mandatory 'creator' (author) metadata".to_string())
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
