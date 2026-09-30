use crate::archive::{open_bounded_file, open_verified_file, ArchiveLimits, DecompressionBudget};
use async_trait::async_trait;
use domain::{BookContentReader, DomainError, EpubChapter};
use epub::doc::EpubDoc;
use std::path::Path;

pub struct EpubContentReader;

impl EpubContentReader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for EpubContentReader {
    fn default() -> Self {
        Self::new()
    }
}

fn percent_decode(raw: &str) -> Result<String, DomainError> {
    let malformed = || DomainError::ValidationError(format!("Malformed percent-encoding in '{raw}'"));
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let pair = bytes.get(index + 1..index + 3).ok_or_else(malformed)?;
            let high = char::from(pair[0]).to_digit(16).ok_or_else(malformed)?;
            let low = char::from(pair[1]).to_digit(16).ok_or_else(malformed)?;
            decoded.push((high * 16 + low) as u8);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| malformed())
}

fn entry_matches(entry_name: &str, requested: &str) -> bool {
    entry_name == requested || entry_name.ends_with(&format!("/{requested}"))
}

fn read_bounded_text(local_path: &Path, entry_name: &str) -> Result<String, DomainError> {
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let mut entry = archive
        .by_name(entry_name)
        .map_err(|e| DomainError::NotFound(format!("Chapter '{entry_name}' not found: {e}")))?;
    let bytes = DecompressionBudget::new(ArchiveLimits::EPUB).read_entry(&mut entry)?;
    String::from_utf8(bytes)
        .map_err(|_| DomainError::ExtractionError(format!("Chapter '{entry_name}' is not valid UTF-8")))
}

async fn run_blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, DomainError> + Send + 'static,
) -> Result<T, DomainError> {
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|e| DomainError::StorageError(format!("Blocking reader task failed: {e}")))?
}

#[async_trait]
impl BookContentReader for EpubContentReader {
    async fn read_chapter(
        &self,
        local_path: &Path,
        page_index: usize,
    ) -> Result<EpubChapter, DomainError> {
        let path = local_path.to_path_buf();
        run_blocking(move || read_chapter_blocking(&path, page_index)).await
    }

    async fn read_resource(
        &self,
        local_path: &Path,
        resource_path: &str,
    ) -> Result<(Vec<u8>, String), DomainError> {
        let path = local_path.to_path_buf();
        let resource = resource_path.to_string();
        run_blocking(move || read_resource_blocking(&path, &resource)).await
    }
}

fn read_chapter_blocking(local_path: &Path, page_index: usize) -> Result<EpubChapter, DomainError> {
    open_verified_file(local_path, ArchiveLimits::EPUB)?;
    let mut doc = EpubDoc::new(local_path)
        .map_err(|e| DomainError::ExtractionError(format!("Failed to open EPUB: {e}")))?;

    let total_pages = doc.get_num_chapters();
    if total_pages == 0 {
        return Err(DomainError::ExtractionError(
            "EPUB has no readable chapters in its spine".to_string(),
        ));
    }
    if page_index >= total_pages {
        return Err(DomainError::NotFound(format!(
            "Chapter {page_index} does not exist (book has {total_pages} chapters)"
        )));
    }
    doc.set_current_chapter(page_index);

    let chapter_path = doc
        .get_current_path()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .ok_or_else(|| DomainError::ExtractionError(format!("Chapter {page_index} has no archive path")))?;
    let html_content = read_bounded_text(local_path, &chapter_path)?;

    Ok(EpubChapter {
        page_index,
        total_pages,
        title: doc.mdata("title").map(|t| t.value.clone()),
        html_content,
        chapter_path: Some(chapter_path),
    })
}

fn read_resource_blocking(local_path: &Path, resource_path: &str) -> Result<(Vec<u8>, String), DomainError> {
    let decoded_path = percent_decode(resource_path.trim_start_matches('/'))?;
    if decoded_path.is_empty() {
        return Err(DomainError::ValidationError("Resource path cannot be empty".to_string()));
    }
    let has_traversal = decoded_path.split('/').any(|segment| segment == "..")
        || decoded_path.contains('\0')
        || decoded_path.contains('\\');
    if has_traversal {
        return Err(DomainError::SecurityError(format!(
            "Invalid resource path: '{resource_path}'"
        )));
    }

    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let target_name = archive
        .file_names()
        .find(|name| entry_matches(name, &decoded_path))
        .map(str::to_string)
        .ok_or_else(|| DomainError::NotFound(format!("Resource '{decoded_path}' not found in EPUB")))?;

    let mut zip_entry = archive
        .by_name(&target_name)
        .map_err(|e| DomainError::NotFound(format!("Resource '{target_name}' not found: {e}")))?;
    let bytes = DecompressionBudget::new(ArchiveLimits::EPUB).read_entry(&mut zip_entry)?;

    let extension = Path::new(&target_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let mime = match extension.as_str() {
        "html" | "xhtml" | "htm" => "application/xhtml+xml; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    };

    Ok((bytes, mime.to_string()))
}
