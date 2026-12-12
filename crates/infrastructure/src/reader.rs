use crate::archive::{open_bounded_file, ArchiveLimits, DecompressionBudget};
use crate::epub_package::{normalised_archive_path, open_epub_package, EpubPackage};
use crate::epub_toc::read_table_of_contents;
pub use crate::reader_package_cache::{PackageCache, PackageCacheLimits, ReaderPackage};
use async_trait::async_trait;
use bytes::Bytes;
use domain::{
    ensure_reader_document_fits, is_reader_document_name, remove_xml_forbidden_characters,
    BookContentReader, BookResource, ChapterLocation, DomainError, EpubChapter, PackageCacheUsage,
    StaticByteStream, StoredEpub, StoredFile, TocEntry, MAX_READER_DOCUMENT_BYTES,
};
use flate2::read::DeflateDecoder;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zip::{CompressionMethod, ZipArchive};

const STREAM_CHUNK_BYTES: usize = 64 * 1024;

const DOCUMENT_LIMITS: ArchiveLimits = ArchiveLimits {
    max_entry_bytes: MAX_READER_DOCUMENT_BYTES,
    ..ArchiveLimits::EPUB
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReaderLimits {
    pub concurrent_documents: usize,
    pub concurrent_streams: usize,
    pub queue_timeout: Duration,
    pub packages: PackageCacheLimits,
}

impl ReaderLimits {
    pub const DEFAULT: Self = Self {
        concurrent_documents: 4,
        concurrent_streams: 256,
        queue_timeout: Duration::from_secs(5),
        packages: PackageCacheLimits::DEFAULT,
    };
}

#[derive(Clone)]
struct PermitPool {
    permits: Arc<Semaphore>,
    queue_timeout: Duration,
}

impl PermitPool {
    fn new(size: usize, queue_timeout: Duration) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(size)),
            queue_timeout,
        }
    }

    async fn acquire(&self) -> Result<OwnedSemaphorePermit, DomainError> {
        let busy = DomainError::ServiceBusy {
            retry_after_seconds: self.queue_timeout.as_secs().max(1),
        };
        tokio::time::timeout(self.queue_timeout, self.permits.clone().acquire_owned())
            .await
            .map_err(|_| busy)?
            .map_err(|e| DomainError::Internal(format!("Reader permits are closed: {e}")))
    }
}

pub struct EpubContentReader {
    documents: PermitPool,
    streams: PermitPool,
    packages: PackageCache,
}

impl EpubContentReader {
    pub fn new() -> Self {
        Self::with_limits(ReaderLimits::DEFAULT)
    }

    pub fn with_limits(limits: ReaderLimits) -> Self {
        Self {
            documents: PermitPool::new(limits.concurrent_documents, limits.queue_timeout),
            streams: PermitPool::new(limits.concurrent_streams, limits.queue_timeout),
            packages: PackageCache::new(limits.packages),
        }
    }

    async fn package(&self, epub: &StoredEpub) -> Result<Arc<ReaderPackage>, DomainError> {
        self.packages
            .package(epub, || async {
                let _document_permit = self.documents.acquire().await?;
                let path = epub.local_path.clone();
                run_blocking(move || {
                    let (mut archive, package) = open_epub_package(&path)?;
                    let contents = read_table_of_contents(&mut archive, &package);
                    Ok(ReaderPackage::index(&package, contents, served_media_type))
                })
                .await
            })
            .await
    }
}

impl Default for EpubContentReader {
    fn default() -> Self {
        Self::new()
    }
}

fn requested_entry_name(resource_path: &str) -> Result<String, DomainError> {
    let entry_name = normalised_archive_path("", resource_path).map_err(|_| {
        DomainError::SecurityError(format!("Invalid resource path: '{resource_path}'"))
    })?;
    if entry_name.is_empty() {
        return Err(DomainError::ValidationError(
            "Resource path cannot be empty".to_string(),
        ));
    }
    Ok(entry_name)
}

fn entry_matches(entry_name: &str, requested: &str) -> bool {
    entry_name == requested || entry_name.ends_with(&format!("/{requested}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OversizedReaderDocument {
    pub entry_name: String,
    pub size_bytes: u64,
}

pub fn oversized_reader_document(
    local_path: &Path,
) -> Result<Option<OversizedReaderDocument>, DomainError> {
    let (mut archive, package) = open_epub_package(local_path)?;
    Ok(oversized_document_in(&mut archive, &package))
}

pub fn oversized_document_in<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    package: &EpubPackage,
) -> Option<OversizedReaderDocument> {
    let mut documents: BTreeSet<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .filter(|name| is_reader_document_name(name))
        .map(Cow::into_owned)
        .collect();
    documents.extend(package.document_paths());
    documents
        .into_iter()
        .filter_map(|entry_name| {
            let size_bytes = archive.by_name(&entry_name).ok()?.size();
            Some(OversizedReaderDocument {
                entry_name,
                size_bytes,
            })
        })
        .find(|document| document.size_bytes > MAX_READER_DOCUMENT_BYTES)
}

fn read_located_document(
    local_path: &Path,
    location: &ChapterLocation,
) -> Result<String, DomainError> {
    let entry_name = location.chapter_path.as_str();
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let mut entry = archive
        .by_name(entry_name)
        .map_err(|e| DomainError::NotFound(format!("Chapter '{entry_name}' not found: {e}")))?;
    if entry.size() != location.declared_bytes {
        return Err(DomainError::ExtractionError(format!(
            "Chapter '{entry_name}' changed while it was being opened"
        )));
    }
    let reserved = ArchiveLimits {
        max_entry_bytes: location.declared_bytes,
        ..DOCUMENT_LIMITS
    };
    let mut bytes = Vec::with_capacity(location.declared_bytes as usize);
    DecompressionBudget::new(reserved).copy_entry(&mut entry, &mut bytes)?;
    let mut text = String::from_utf8(bytes).map_err(|_| {
        DomainError::ExtractionError(format!("Chapter '{entry_name}' is not valid UTF-8"))
    })?;
    remove_xml_forbidden_characters(&mut text);
    Ok(text)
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
    async fn count_chapters(&self, epub: &StoredEpub) -> Result<usize, DomainError> {
        let package = self.package(epub).await?;
        readable_chapter_count(&package)
    }

    async fn locate_chapter(
        &self,
        epub: &StoredEpub,
        page_index: usize,
    ) -> Result<ChapterLocation, DomainError> {
        let package = self.package(epub).await?;
        let _document_permit = self.documents.acquire().await?;
        let path = epub.local_path.clone();
        run_blocking(move || locate_chapter_blocking(&path, &package, page_index)).await
    }

    async fn read_located_chapter(
        &self,
        local_path: &Path,
        location: ChapterLocation,
    ) -> Result<EpubChapter, DomainError> {
        let _document_permit = self.documents.acquire().await?;
        let path = local_path.to_path_buf();
        run_blocking(move || {
            let html_content = read_located_document(&path, &location)?;
            Ok(EpubChapter {
                page_index: location.page_index,
                total_pages: location.total_pages,
                title: location.title,
                html_content,
                chapter_path: Some(location.chapter_path),
            })
        })
        .await
    }

    async fn open_resource(
        &self,
        epub: &StoredEpub,
        resource_path: &str,
    ) -> Result<BookResource, DomainError> {
        let entry_name = requested_entry_name(resource_path)?;
        let package = self.package(epub).await?;
        let document_permit = self.documents.acquire().await?;
        let path = epub.local_path.clone();
        let streams = self.streams.clone();
        run_blocking(move || {
            let opened = open_resource_blocking(&path, &package, &entry_name, streams);
            drop(document_permit);
            opened
        })
        .await
    }

    async fn table_of_contents(&self, epub: &StoredEpub) -> Result<Vec<TocEntry>, DomainError> {
        Ok(self.package(epub).await?.contents().to_vec())
    }

    fn package_cache_usage(&self) -> PackageCacheUsage {
        self.packages.usage()
    }

    fn evict_file(&self, file_id: uuid::Uuid) {
        self.packages.evict(file_id);
    }
}

fn readable_chapter_count(package: &ReaderPackage) -> Result<usize, DomainError> {
    match package.chapter_count() {
        0 => Err(DomainError::ExtractionError(
            "EPUB has no readable chapters in its spine".to_string(),
        )),
        count => Ok(count),
    }
}

fn locate_chapter_blocking(
    local_path: &Path,
    package: &ReaderPackage,
    page_index: usize,
) -> Result<ChapterLocation, DomainError> {
    let total_pages = readable_chapter_count(package)?;
    if page_index >= total_pages {
        return Err(DomainError::NotFound(format!(
            "Chapter {page_index} does not exist (book has {total_pages} chapters)"
        )));
    }
    let chapter_path = package
        .chapter_path(page_index)
        .ok_or_else(|| {
            DomainError::ExtractionError(format!("Chapter {page_index} has no archive path"))
        })?
        .to_string();
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let declared_bytes = archive
        .by_name(&chapter_path)
        .map_err(|e| DomainError::NotFound(format!("Chapter '{chapter_path}' not found: {e}")))?
        .size();
    ensure_reader_document_fits(&chapter_path, declared_bytes)?;

    Ok(ChapterLocation {
        page_index,
        total_pages,
        title: package.title().map(str::to_string),
        chapter_path,
        declared_bytes,
    })
}

enum EntryLayout {
    Stored {
        data_start: u64,
    },
    Deflated {
        data_start: u64,
        compressed_size: u64,
    },
}

struct ArchivedResource {
    file: File,
    entry_name: String,
    size_bytes: u64,
    layout: EntryLayout,
    streams: PermitPool,
}

struct ResourceCursor {
    source: Box<dyn Read + Send>,
    entry_name: String,
    bytes_to_skip: u64,
    bytes_remaining: u64,
    window_length: u64,
    _stream_permit: OwnedSemaphorePermit,
}

impl ResourceCursor {
    fn next_chunk(&mut self) -> Result<Option<Bytes>, DomainError> {
        let mut chunk = vec![0u8; STREAM_CHUNK_BYTES];
        while self.bytes_remaining > 0 {
            let wanted =
                (self.bytes_to_skip + self.bytes_remaining).min(STREAM_CHUNK_BYTES as u64) as usize;
            let read = self.source.read(&mut chunk[..wanted]).map_err(|e| {
                DomainError::ExtractionError(format!("Cannot read '{}': {e}", self.entry_name))
            })?;
            if read == 0 {
                return Err(DomainError::ExtractionError(format!(
                    "Resource '{}' ended after {} of {} bytes",
                    self.entry_name,
                    self.window_length - self.bytes_remaining,
                    self.window_length
                )));
            }
            let skipped = self.bytes_to_skip.min(read as u64) as usize;
            self.bytes_to_skip -= skipped as u64;
            if skipped < read {
                self.bytes_remaining -= (read - skipped) as u64;
                chunk.truncate(read);
                return Ok(Some(Bytes::from(chunk).slice(skipped..)));
            }
        }
        Ok(None)
    }
}

impl ArchivedResource {
    fn open_window(
        self,
        start: u64,
        length: u64,
        stream_permit: OwnedSemaphorePermit,
    ) -> Result<ResourceCursor, DomainError> {
        let Self {
            mut file,
            entry_name,
            layout,
            ..
        } = self;
        let seek_failed = |e: std::io::Error| {
            DomainError::StorageError(format!("Cannot seek to '{entry_name}': {e}"))
        };
        let (source, bytes_to_skip): (Box<dyn Read + Send>, u64) = match layout {
            EntryLayout::Stored { data_start } => {
                file.seek(SeekFrom::Start(data_start + start))
                    .map_err(seek_failed)?;
                (Box::new(file.take(length)), 0)
            }
            EntryLayout::Deflated {
                data_start,
                compressed_size,
            } => {
                file.seek(SeekFrom::Start(data_start))
                    .map_err(seek_failed)?;
                (
                    Box::new(DeflateDecoder::new(file.take(compressed_size))),
                    start,
                )
            }
        };
        Ok(ResourceCursor {
            source,
            entry_name,
            bytes_to_skip,
            bytes_remaining: length,
            window_length: length,
            _stream_permit: stream_permit,
        })
    }
}

#[async_trait]
impl StoredFile for ArchivedResource {
    fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    async fn into_stream(
        self: Box<Self>,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let within_entry = start
            .checked_add(length)
            .is_some_and(|end| end <= self.size_bytes);
        if !within_entry {
            return Err(DomainError::ValidationError(format!(
                "Byte range {start}+{length} is outside resource of {} bytes",
                self.size_bytes
            )));
        }
        let stream_permit = self.streams.acquire().await?;
        let cursor = run_blocking(move || self.open_window(start, length, stream_permit)).await?;
        let stream = futures_util::stream::try_unfold(cursor, |mut cursor| async move {
            let (cursor, chunk) = tokio::task::spawn_blocking(move || {
                let chunk = cursor.next_chunk();
                (cursor, chunk)
            })
            .await
            .map_err(std::io::Error::other)?;
            let chunk = chunk.map_err(|e| std::io::Error::other(e.to_string()))?;
            Ok(chunk.map(|bytes| (bytes, cursor)))
        });
        Ok(Box::pin(stream))
    }
}

fn open_resource_blocking(
    local_path: &Path,
    package: &ReaderPackage,
    requested_name: &str,
    streams: PermitPool,
) -> Result<BookResource, DomainError> {
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let target_name = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|name| entry_matches(name, requested_name))
        .map(Cow::into_owned)
        .ok_or_else(|| {
            DomainError::NotFound(format!("Resource '{requested_name}' not found in EPUB"))
        })?;

    let (size_bytes, layout) = {
        let zip_entry = archive.by_name(&target_name).map_err(|e| {
            DomainError::NotFound(format!("Resource '{target_name}' not found: {e}"))
        })?;
        let data_start = zip_entry.data_start().ok_or_else(|| {
            DomainError::ExtractionError(format!("Cannot locate the data of entry '{target_name}'"))
        })?;
        let layout = match zip_entry.compression() {
            CompressionMethod::Stored if zip_entry.compressed_size() == zip_entry.size() => {
                EntryLayout::Stored { data_start }
            }
            CompressionMethod::Stored => {
                return Err(DomainError::SecurityError(format!(
                    "Stored entry '{target_name}' declares {} bytes but holds {}",
                    zip_entry.size(),
                    zip_entry.compressed_size()
                )));
            }
            CompressionMethod::Deflated => EntryLayout::Deflated {
                data_start,
                compressed_size: zip_entry.compressed_size(),
            },
            other => {
                return Err(DomainError::UnsupportedFormat(format!(
                    "EPUB entry '{target_name}' uses compression method {other}, only stored and deflated are allowed"
                )));
            }
        };
        (zip_entry.size(), layout)
    };

    let mime = package
        .media_type_of(&target_name)
        .unwrap_or_else(|| extension_media_type(&target_name));

    if is_document_mime(mime) {
        ensure_reader_document_fits(&target_name, size_bytes)?;
    }

    Ok(BookResource {
        mime: mime.to_string(),
        spine_index: package.chapter_index(&target_name),
        content: Box::new(ArchivedResource {
            file: archive.into_inner(),
            entry_name: target_name,
            size_bytes,
            layout,
            streams,
        }),
    })
}

const OPAQUE_MEDIA_TYPE: &str = "application/octet-stream";

const SERVED_MEDIA_TYPES: [(&str, &str); 31] = [
    (
        "application/xhtml+xml",
        "application/xhtml+xml; charset=utf-8",
    ),
    ("text/html", "text/html; charset=utf-8"),
    ("text/css", "text/css; charset=utf-8"),
    ("image/jpeg", "image/jpeg"),
    ("image/jpg", "image/jpeg"),
    ("image/png", "image/png"),
    ("image/gif", "image/gif"),
    ("image/webp", "image/webp"),
    ("image/svg+xml", "image/svg+xml"),
    ("font/woff", "font/woff"),
    ("font/woff2", "font/woff2"),
    ("font/ttf", "font/ttf"),
    ("font/otf", "font/otf"),
    ("application/font-woff", "font/woff"),
    ("application/font-woff2", "font/woff2"),
    ("application/x-font-ttf", "font/ttf"),
    ("application/x-font-truetype", "font/ttf"),
    ("application/vnd.ms-opentype", "font/otf"),
    ("application/x-font-opentype", "font/otf"),
    ("audio/mpeg", "audio/mpeg"),
    ("audio/mp4", "audio/mp4"),
    ("audio/aac", "audio/aac"),
    ("audio/ogg", "audio/ogg"),
    ("audio/opus", "audio/opus"),
    ("audio/webm", "audio/webm"),
    ("audio/wav", "audio/wav"),
    ("audio/flac", "audio/flac"),
    ("video/mp4", "video/mp4"),
    ("video/webm", "video/webm"),
    ("video/ogg", "video/ogg"),
    ("video/quicktime", "video/quicktime"),
];

fn served_media_type(declared: &str) -> &'static str {
    let essence = declared
        .split_once(';')
        .map_or(declared, |(essence, _)| essence)
        .trim();
    SERVED_MEDIA_TYPES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(essence))
        .map_or(OPAQUE_MEDIA_TYPE, |(_, served)| served)
}

fn extension_media_type(entry_name: &str) -> &'static str {
    let extension = Path::new(entry_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let essence = match extension.as_str() {
        "html" | "xhtml" | "htm" => "application/xhtml+xml",
        "css" => "text/css",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        _ => OPAQUE_MEDIA_TYPE,
    };
    served_media_type(essence)
}

fn is_document_mime(mime: &str) -> bool {
    mime.starts_with("application/xhtml+xml") || mime.starts_with("text/html")
}
