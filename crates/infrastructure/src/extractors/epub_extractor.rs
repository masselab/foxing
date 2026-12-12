use crate::epub_package::{open_epub_package, package_entry_name, EpubCover};
use crate::reader::oversized_document_in;
use crate::text::html_to_plain_text;
use async_trait::async_trait;
use domain::{
    BookFormat, DomainError, ExtractedCover, ExtractedMetadata, FormatExtractor, MAX_COVER_BYTES,
    MAX_READER_DOCUMENT_BYTES,
};
use std::io::{Read, Seek};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Semaphore;
use zip::ZipArchive;

const CONCURRENT_PACKAGE_READS: usize = 4;

pub struct EpubExtractor {
    package_reads: Arc<Semaphore>,
}

impl EpubExtractor {
    pub fn new() -> Self {
        Self {
            package_reads: Arc::new(Semaphore::new(CONCURRENT_PACKAGE_READS)),
        }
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
        let package_read = self
            .package_reads
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| {
                DomainError::Internal(format!("EPUB package read permits are closed: {e}"))
            })?;
        tokio::task::spawn_blocking(move || {
            let _package_read = package_read;
            extract_epub_metadata(&path)
        })
        .await
        .map_err(|e| {
            DomainError::ExtractionError(format!("Metadata extraction task failed: {e}"))
        })?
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
    let title = package
        .title()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            DomainError::ExtractionError(
                "The EPUB is missing its mandatory 'title' metadata".to_string(),
            )
        })?;

    let contributors = package.contributors();
    if contributors.is_empty() {
        return Err(DomainError::ExtractionError(
            "The EPUB is missing its mandatory 'creator' (author) metadata".to_string(),
        ));
    }

    let description = package
        .description()
        .map(html_to_plain_text)
        .filter(|description| !description.is_empty());

    let cover_image = package
        .cover()
        .and_then(|cover| cover_within_cap(&mut archive, cover))
        .transpose()?
        .map(|(data, mime)| {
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
        contributors,
        series: package.series(),
        tags: package.subjects(),
        title_sort: package.title_sort(),
        publisher: package.publisher(),
        published: package.published(),
        languages: package.languages(),
        identifiers: package.identifiers(),
        description,
        cover_image,
    })
}

fn cover_within_cap<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    cover: EpubCover<'_>,
) -> Option<Result<(Vec<u8>, String), DomainError>> {
    let entry_name = package_entry_name(archive, cover.path)?;
    let mut entry = archive.by_name(&entry_name).ok()?;
    let size_bytes = entry.size();
    if size_bytes > MAX_COVER_BYTES {
        tracing::warn!(
            "EPUB cover '{entry_name}' holds {size_bytes} bytes, above the {} MiB cover limit; the book is added without a cover",
            MAX_COVER_BYTES / (1024 * 1024)
        );
        return None;
    }
    let mut data = Vec::with_capacity(size_bytes as usize);
    let read = (&mut entry)
        .take(MAX_COVER_BYTES)
        .read_to_end(&mut data)
        .map_err(|e| {
            DomainError::ExtractionError(format!("Cannot read the EPUB cover '{entry_name}': {e}"))
        });
    Some(read.map(|_| (data, cover.media_type.to_string())))
}
