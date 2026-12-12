use crate::catalog::ContentDigest;
use crate::errors::DomainError;
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::BoxStream;
use std::io;
use std::path::PathBuf;
use uuid::Uuid;

pub type StaticByteStream = BoxStream<'static, Result<Bytes, io::Error>>;
pub type ByteStream<'a> = BoxStream<'a, Result<Bytes, io::Error>>;

#[async_trait]
pub trait StoredFile: Send {
    fn size_bytes(&self) -> u64;
    async fn into_stream(
        self: Box<Self>,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError>;
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn save_file(
        &self,
        relative_path: &str,
        stream: ByteStream<'_>,
    ) -> Result<u64, DomainError>;
    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError>;
    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError>;
    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError>;
    async fn move_file(
        &self,
        from_relative_path: &str,
        to_relative_path: &str,
    ) -> Result<(), DomainError>;
    async fn replace_file(
        &self,
        from_relative_path: &str,
        to_relative_path: &str,
    ) -> Result<(), DomainError>;
    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError>;
    async fn fingerprint(
        &self,
        relative_path: &str,
    ) -> Result<crate::catalog::FileFingerprint, DomainError>;
    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError>;
    async fn remove_empty_directory(&self, relative_path: &str) -> Result<(), DomainError>;
    async fn prune_directory_if_empty(&self, relative_path: &str) -> Result<(), DomainError>;
    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError>;
    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError>;
}

pub const MAX_READER_DOCUMENT_BYTES: u64 = 16 * 1024 * 1024;

pub fn ensure_reader_document_fits(
    document_name: &str,
    size_bytes: u64,
) -> Result<(), DomainError> {
    if size_bytes > MAX_READER_DOCUMENT_BYTES {
        return Err(DomainError::TooLarge(format!(
            "'{document_name}' holds more than {} MiB of text, which is above what the reader opens",
            MAX_READER_DOCUMENT_BYTES / (1024 * 1024)
        )));
    }
    Ok(())
}

pub const MAX_COVER_BYTES: u64 = 20 * 1024 * 1024;

pub const MAX_PACKAGE_DOCUMENT_BYTES: u64 = 4 * 1024 * 1024;

pub fn ensure_package_document_fits(
    document_name: &str,
    size_bytes: u64,
) -> Result<(), DomainError> {
    if size_bytes > MAX_PACKAGE_DOCUMENT_BYTES {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB package file '{document_name}' holds {size_bytes} bytes; package files are limited to {} MiB",
            MAX_PACKAGE_DOCUMENT_BYTES / (1024 * 1024)
        )));
    }
    Ok(())
}

pub fn remove_xml_forbidden_characters(text: &mut String) {
    text.retain(|character| !is_xml_forbidden_character(character));
}

fn is_xml_forbidden_character(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}

pub fn is_reader_document_name(entry_name: &str) -> bool {
    std::path::Path::new(entry_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["html", "xhtml", "htm"]
                .iter()
                .any(|document| extension.eq_ignore_ascii_case(document))
        })
}

pub struct BookResource {
    pub mime: String,
    pub spine_index: Option<usize>,
    pub content: Box<dyn StoredFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterLocation {
    pub page_index: usize,
    pub total_pages: usize,
    pub title: Option<String>,
    pub chapter_path: String,
    pub declared_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEpub {
    pub file_id: Uuid,
    pub content_digest: Option<ContentDigest>,
    pub local_path: PathBuf,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PackageCacheUsage {
    pub parses: u64,
    pub packages: usize,
    pub bytes: u64,
}

#[async_trait]
pub trait BookContentReader: Send + Sync {
    async fn count_chapters(&self, epub: &StoredEpub) -> Result<usize, DomainError>;
    async fn locate_chapter(
        &self,
        epub: &StoredEpub,
        page_index: usize,
    ) -> Result<ChapterLocation, DomainError>;
    async fn read_located_chapter(
        &self,
        local_path: &std::path::Path,
        location: ChapterLocation,
    ) -> Result<crate::entities::EpubChapter, DomainError>;
    async fn read_chapter(
        &self,
        epub: &StoredEpub,
        page_index: usize,
    ) -> Result<crate::entities::EpubChapter, DomainError> {
        let location = self.locate_chapter(epub, page_index).await?;
        self.read_located_chapter(&epub.local_path, location).await
    }
    async fn open_resource(
        &self,
        epub: &StoredEpub,
        resource_path: &str,
    ) -> Result<BookResource, DomainError>;
    async fn table_of_contents(&self, epub: &StoredEpub) -> Result<Vec<TocEntry>, DomainError>;
    fn package_cache_usage(&self) -> PackageCacheUsage;
    fn evict_file(&self, file_id: Uuid);
}

#[async_trait]
pub trait BookCompressor: Send + Sync {
    async fn write_compressed_copy(
        &self,
        source: &std::path::Path,
        destination: &std::path::Path,
    ) -> Result<u64, DomainError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    pub title: String,
    pub depth: u8,
    pub position: usize,
    pub anchor: Option<String>,
}

pub const MAX_TOC_ENTRIES: usize = 2000;
pub const MAX_TOC_DEPTH: u8 = 6;
pub const MAX_TOC_TITLE_CHARS: usize = 200;

pub fn toc_title(raw: &str) -> Option<String> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let title = words.join(" ");
    Some(match title.char_indices().nth(MAX_TOC_TITLE_CHARS) {
        Some((cut, _)) => format!("{}…", title[..cut].trim_end()),
        None => title,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfPageSize {
    pub width: f32,
    pub height: f32,
}

#[async_trait]
pub trait PdfPageRenderer: Send + Sync {
    async fn page_sizes(
        &self,
        file_id: Uuid,
        local_path: &std::path::Path,
    ) -> Result<Vec<PdfPageSize>, DomainError>;
    async fn render_page(
        &self,
        file_id: Uuid,
        local_path: &std::path::Path,
        page_index: usize,
        width_px: u32,
    ) -> Result<std::sync::Arc<[u8]>, DomainError>;
    async fn outline(
        &self,
        file_id: Uuid,
        local_path: &std::path::Path,
    ) -> Result<Vec<TocEntry>, DomainError>;
    fn evict_file(&self, file_id: Uuid);
}
