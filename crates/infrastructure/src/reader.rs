use crate::archive::{open_bounded_file, open_verified_file, ArchiveLimits, DecompressionBudget};
use async_trait::async_trait;
use bytes::Bytes;
use domain::{BookContentReader, BookResource, DomainError, EpubChapter, StaticByteStream, StoredFile};
use epub::doc::EpubDoc;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use tokio::sync::mpsc;
use zip::{CompressionMethod, ZipArchive};

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const STREAM_QUEUE_CHUNKS: usize = 4;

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

    async fn open_resource(
        &self,
        local_path: &Path,
        resource_path: &str,
    ) -> Result<BookResource, DomainError> {
        let path = local_path.to_path_buf();
        let resource = resource_path.to_string();
        run_blocking(move || open_resource_blocking(&path, &resource)).await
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

enum EntryLayout {
    Stored { data_start: u64 },
    Deflated,
}

struct ArchivedResource {
    archive: ZipArchive<File>,
    entry_name: String,
    size_bytes: u64,
    layout: EntryLayout,
}

struct ChannelSink {
    sender: mpsc::Sender<std::io::Result<Bytes>>,
}

impl Write for ChannelSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.sender
            .blocking_send(Ok(Bytes::copy_from_slice(buf)))
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "resource reader went away"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl ArchivedResource {
    fn copy_window(self, start: u64, length: u64, sink: &mut ChannelSink) -> Result<u64, DomainError> {
        let Self {
            mut archive,
            entry_name,
            layout,
            ..
        } = self;
        match layout {
            EntryLayout::Stored { data_start } => {
                let mut file = archive.into_inner();
                file.seek(SeekFrom::Start(data_start + start))
                    .map_err(|e| DomainError::StorageError(format!("Cannot seek to '{entry_name}': {e}")))?;
                copy_stored_window(&mut file.take(length), &entry_name, sink)
            }
            EntryLayout::Deflated => {
                let mut entry = archive
                    .by_name(&entry_name)
                    .map_err(|e| DomainError::NotFound(format!("Resource '{entry_name}' not found: {e}")))?;
                DecompressionBudget::new(ArchiveLimits::EPUB).copy_entry_window(&mut entry, start, length, sink)
            }
        }
    }
}

fn copy_stored_window(source: &mut impl Read, entry_name: &str, sink: &mut ChannelSink) -> Result<u64, DomainError> {
    let mut chunk = vec![0u8; STREAM_CHUNK_BYTES];
    let mut written = 0u64;
    loop {
        let read = source
            .read(&mut chunk)
            .map_err(|e| DomainError::StorageError(format!("Cannot read '{entry_name}': {e}")))?;
        if read == 0 {
            return Ok(written);
        }
        sink.write_all(&chunk[..read])
            .map_err(|e| DomainError::StorageError(format!("Cannot write '{entry_name}': {e}")))?;
        written += read as u64;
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
        let (sender, receiver) = mpsc::channel(STREAM_QUEUE_CHUNKS);
        tokio::task::spawn_blocking(move || {
            let mut sink = ChannelSink { sender };
            let entry_name = self.entry_name.clone();
            let outcome = self.copy_window(start, length, &mut sink);
            let failure = match outcome {
                Ok(written) if written == length => return,
                Ok(written) => format!("Resource '{entry_name}' ended after {written} of {length} bytes"),
                Err(error) => error.to_string(),
            };
            let _ = sink.sender.blocking_send(Err(std::io::Error::other(failure)));
        });
        let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|item| (item, receiver))
        });
        Ok(Box::pin(stream))
    }
}

fn open_resource_blocking(local_path: &Path, resource_path: &str) -> Result<BookResource, DomainError> {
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
            _ => EntryLayout::Deflated,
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

    Ok(BookResource {
        mime: mime.to_string(),
        content: Box::new(ArchivedResource {
            archive,
            entry_name: target_name,
            size_bytes,
            layout,
        }),
    })
}
