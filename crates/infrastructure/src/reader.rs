use async_trait::async_trait;
use domain::{BookContentReader, DomainError, EpubChapter};
use epub::doc::EpubDoc;
use std::io::Read;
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

fn decode_url_path(s: &str) -> String {
    let mut result = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                result.push(byte);
                i += 3;
                continue;
            }
        }
        result.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&result).to_string()
}

#[async_trait]
impl BookContentReader for EpubContentReader {
    async fn read_chapter(
        &self,
        local_path: &Path,
        page_index: usize,
    ) -> Result<EpubChapter, DomainError> {
        let mut doc = EpubDoc::new(local_path).map_err(|e| {
            DomainError::ExtractionError(format!("Failed to open EPUB: {e}"))
        })?;

        let total_pages = doc.get_num_chapters();
        if total_pages == 0 {
            return Ok(EpubChapter {
                page_index: 0,
                total_pages: 0,
                title: doc.mdata("title").map(|t| t.value.clone()),
                html_content: String::new(),
                chapter_path: None,
            });
        }

        let target_page = page_index.min(total_pages.saturating_sub(1));
        doc.set_current_chapter(target_page);

        let html_content = doc
            .get_current_str()
            .map(|(c, _mime)| c)
            .unwrap_or_default();

        let chapter_path = doc
            .get_current_path()
            .map(|p| p.to_string_lossy().replace('\\', "/"));

        let title = doc.mdata("title").map(|t| t.value.clone());

        Ok(EpubChapter {
            page_index: target_page,
            total_pages,
            title,
            html_content,
            chapter_path,
        })
    }

    async fn read_resource(
        &self,
        local_path: &Path,
        resource_path: &str,
    ) -> Result<(Vec<u8>, String), DomainError> {
        let clean_path = resource_path.trim_start_matches('/');
        if clean_path.contains("..") || clean_path.contains('\0') {
            return Err(DomainError::SecurityError(format!(
                "Invalid resource path: '{resource_path}'"
            )));
        }

        let file = std::fs::File::open(local_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to open EPUB file: {e}")))?;

        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| DomainError::ExtractionError(format!("Failed to read EPUB archive: {e}")))?;

        let decoded_path = decode_url_path(clean_path);

        let found_name = if archive.by_name(clean_path).is_ok() {
            Some(clean_path.to_string())
        } else if archive.by_name(&decoded_path).is_ok() {
            Some(decoded_path.clone())
        } else {
            let names: Vec<String> = archive.file_names().map(|s| s.to_string()).collect();
            names
                .into_iter()
                .find(|name| {
                    name.ends_with(clean_path)
                        || name.ends_with(&decoded_path)
                        || name.eq_ignore_ascii_case(clean_path)
                })
        };

        let target_name = found_name.ok_or_else(|| {
            DomainError::NotFound(format!("Resource '{clean_path}' not found in EPUB"))
        })?;

        let mut zip_entry = archive
            .by_name(&target_name)
            .map_err(|e| DomainError::NotFound(format!("Resource '{target_name}' not found: {e}")))?;

        let mut bytes = Vec::with_capacity(zip_entry.size() as usize);
        zip_entry
            .read_to_end(&mut bytes)
            .map_err(|e| DomainError::StorageError(format!("Failed to read resource bytes: {e}")))?;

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
            "js" => "application/javascript",
            _ => "application/octet-stream",
        };

        Ok((bytes, mime.to_string()))
    }
}
