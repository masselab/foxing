use crate::archive::{open_bounded_file, open_verified_file, ArchiveLimits, DecompressionBudget};
use async_trait::async_trait;
use bytes::Bytes;
use domain::{
    ensure_reader_document_fits, remove_xml_forbidden_characters, BookContentReader, BookResource, ChapterLocation, DomainError, EpubChapter,
    is_reader_document_name, StaticByteStream, StoredFile, MAX_READER_DOCUMENT_BYTES,
};
use epub::doc::EpubDoc;
use flate2::read::DeflateDecoder;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zip::CompressionMethod;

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
}

impl ReaderLimits {
    pub const DEFAULT: Self = Self {
        concurrent_documents: 4,
        concurrent_streams: 256,
        queue_timeout: Duration::from_secs(5),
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
}

impl EpubContentReader {
    pub fn new() -> Self {
        Self::with_limits(ReaderLimits::DEFAULT)
    }

    pub fn with_limits(limits: ReaderLimits) -> Self {
        Self {
            documents: PermitPool::new(limits.concurrent_documents, limits.queue_timeout),
            streams: PermitPool::new(limits.concurrent_streams, limits.queue_timeout),
        }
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

fn declared_document_bytes(local_path: &Path, entry_name: &str) -> Result<u64, DomainError> {
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB)?;
    let entry = archive
        .by_name(entry_name)
        .map_err(|e| DomainError::NotFound(format!("Chapter '{entry_name}' not found: {e}")))?;
    ensure_reader_document_fits(entry_name, entry.size())?;
    Ok(entry.size())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OversizedReaderDocument {
    pub entry_name: String,
    pub size_bytes: u64,
}

fn is_document_media_type(media_type: &str) -> bool {
    let essence = media_type.split_once(';').map_or(media_type, |(essence, _)| essence).trim();
    essence.eq_ignore_ascii_case("application/xhtml+xml") || essence.eq_ignore_ascii_case("text/html")
}

fn reader_document_names(local_path: &Path, entry_names: &[String]) -> BTreeSet<String> {
    let mut documents: BTreeSet<String> = entry_names
        .iter()
        .filter(|name| is_reader_document_name(name))
        .cloned()
        .collect();
    if let Ok(doc) = EpubDoc::new(local_path) {
        let manifest_documents = doc.resources.values().filter(|item| is_document_media_type(&item.mime));
        let spine_documents = doc.spine.iter().filter_map(|item| doc.resources.get(&item.idref));
        documents.extend(
            manifest_documents
                .chain(spine_documents)
                .map(|item| item.path.to_string_lossy().replace('\\', "/")),
        );
    }
    documents
}

pub fn oversized_reader_document(local_path: &Path) -> Option<OversizedReaderDocument> {
    let mut archive = open_bounded_file(local_path, ArchiveLimits::EPUB).ok()?;
    let entry_names: Vec<String> = archive.file_names().map(str::to_string).collect();
    reader_document_names(local_path, &entry_names)
        .into_iter()
        .filter_map(|entry_name| {
            let size_bytes = archive.by_name(&entry_name).ok()?.size();
            Some(OversizedReaderDocument { entry_name, size_bytes })
        })
        .find(|document| document.size_bytes > MAX_READER_DOCUMENT_BYTES)
}

fn read_located_document(local_path: &Path, location: &ChapterLocation) -> Result<String, DomainError> {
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
    let mut text = String::from_utf8(bytes)
        .map_err(|_| DomainError::ExtractionError(format!("Chapter '{entry_name}' is not valid UTF-8")))?;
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
    async fn locate_chapter(&self, local_path: &Path, page_index: usize) -> Result<ChapterLocation, DomainError> {
        let _document_permit = self.documents.acquire().await?;
        let path = local_path.to_path_buf();
        run_blocking(move || locate_chapter_blocking(&path, page_index)).await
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
        local_path: &Path,
        resource_path: &str,
    ) -> Result<BookResource, DomainError> {
        let path = local_path.to_path_buf();
        let resource = resource_path.to_string();
        let streams = self.streams.clone();
        run_blocking(move || open_resource_blocking(&path, &resource, streams)).await
    }
}

fn locate_chapter_blocking(local_path: &Path, page_index: usize) -> Result<ChapterLocation, DomainError> {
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
    let declared_bytes = declared_document_bytes(local_path, &chapter_path)?;

    Ok(ChapterLocation {
        page_index,
        total_pages,
        title: doc.mdata("title").map(|t| t.value.clone()),
        chapter_path,
        declared_bytes,
    })
}

enum EntryLayout {
    Stored { data_start: u64 },
    Deflated { data_start: u64, compressed_size: u64 },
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
            let wanted = (self.bytes_to_skip + self.bytes_remaining).min(STREAM_CHUNK_BYTES as u64) as usize;
            let read = self
                .source
                .read(&mut chunk[..wanted])
                .map_err(|e| DomainError::ExtractionError(format!("Cannot read '{}': {e}", self.entry_name)))?;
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
        let seek_failed = |e: std::io::Error| DomainError::StorageError(format!("Cannot seek to '{entry_name}': {e}"));
        let (source, bytes_to_skip): (Box<dyn Read + Send>, u64) = match layout {
            EntryLayout::Stored { data_start } => {
                file.seek(SeekFrom::Start(data_start + start)).map_err(seek_failed)?;
                (Box::new(file.take(length)), 0)
            }
            EntryLayout::Deflated {
                data_start,
                compressed_size,
            } => {
                file.seek(SeekFrom::Start(data_start)).map_err(seek_failed)?;
                (Box::new(DeflateDecoder::new(file.take(compressed_size))), start)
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

    async fn into_stream(self: Box<Self>, start: u64, length: u64) -> Result<StaticByteStream, DomainError> {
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
    resource_path: &str,
    streams: PermitPool,
) -> Result<BookResource, DomainError> {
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

    let (size_bytes, layout) = {
        let zip_entry = archive
            .by_name(&target_name)
            .map_err(|e| DomainError::NotFound(format!("Resource '{target_name}' not found: {e}")))?;
        let layout = match zip_entry.compression() {
            CompressionMethod::Stored if zip_entry.compressed_size() == zip_entry.size() => EntryLayout::Stored {
                data_start: zip_entry.data_start(),
            },
            CompressionMethod::Stored => {
                return Err(DomainError::SecurityError(format!(
                    "Stored entry '{target_name}' declares {} bytes but holds {}",
                    zip_entry.size(),
                    zip_entry.compressed_size()
                )));
            }
            CompressionMethod::Deflated => EntryLayout::Deflated {
                data_start: zip_entry.data_start(),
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

    if is_document_mime(mime) {
        ensure_reader_document_fits(&target_name, size_bytes)?;
    }

    Ok(BookResource {
        mime: mime.to_string(),
        content: Box::new(ArchivedResource {
            file: archive.into_inner(),
            entry_name: target_name,
            size_bytes,
            layout,
            streams,
        }),
    })
}

fn is_document_mime(mime: &str) -> bool {
    mime.starts_with("application/xhtml+xml") || mime.starts_with("text/html")
}
