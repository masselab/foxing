use domain::{BookContentReader, DomainError, StaticByteStream, MAX_READER_DOCUMENT_BYTES};
use futures_util::TryStreamExt;
use infrastructure::reader::{EpubContentReader, ReaderLimits};
use std::io::Write;
use std::path::Path;
use std::time::Duration;
use tempfile::NamedTempFile;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MEDIA_BYTES: usize = 1024 * 1024 + 777;
const IDLE_STREAMS_PER_METHOD: usize = 6;
const STARVATION_DEADLINE: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(10)
} else {
    Duration::from_secs(2)
};

fn media() -> Vec<u8> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    (0..MEDIA_BYTES)
        .map(|index| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if index % 2 == 0 {
                b'a' + (state % 3) as u8
            } else {
                (state >> 32) as u8
            }
        })
        .collect()
}

fn epub_with(entries: &[(&str, CompressionMethod, &[u8])]) -> NamedTempFile {
    let mut file = NamedTempFile::new().unwrap();
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer
        .start_file("META-INF/container.xml", deflated)
        .unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    writer.start_file("OEBPS/content.opf", deflated).unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Limits</dc:title><dc:creator>Limit Author</dc:creator><dc:identifier id="id">limits</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#)
        .unwrap();
    for (name, method, content) in entries {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default()
                    .compression_method(*method)
                    .large_file(true),
            )
            .unwrap();
        writer.write_all(content).unwrap();
    }
    file.write_all(&writer.finish().unwrap().into_inner())
        .unwrap();
    file
}

fn media_epub() -> NamedTempFile {
    let media = media();
    epub_with(&[
        (
            "OEBPS/ch1.xhtml",
            CompressionMethod::Deflated,
            b"<html><body><p>one</p></body></html>",
        ),
        ("OEBPS/stored.bin", CompressionMethod::Stored, &media),
        ("OEBPS/deflated.bin", CompressionMethod::Deflated, &media),
    ])
}

async fn open_stream(
    reader: &EpubContentReader,
    epub: &Path,
    entry: &str,
) -> Result<StaticByteStream, DomainError> {
    let resource = reader.open_resource(&stored(epub), entry).await?;
    let size = resource.content.size_bytes();
    resource.content.into_stream(0, size).await
}

async fn drain(stream: StaticByteStream) -> Vec<u8> {
    stream
        .try_fold(Vec::new(), |mut body, chunk| async move {
            body.extend_from_slice(&chunk);
            Ok(body)
        })
        .await
        .unwrap()
}

#[test]
fn idle_resource_streams_do_not_hold_blocking_threads() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(30), async {
            let epub = media_epub();
            let reader = EpubContentReader::new();
            let mut idle = Vec::new();
            for entry in ["OEBPS/stored.bin", "OEBPS/deflated.bin"] {
                for _ in 0..IDLE_STREAMS_PER_METHOD {
                    let mut stream = open_stream(&reader, epub.path(), entry).await.unwrap();
                    let first = stream.try_next().await.unwrap().unwrap();
                    idle.push((first, stream));
                }
            }

            let other_blocking_work =
                tokio::time::timeout(STARVATION_DEADLINE, tokio::task::spawn_blocking(|| 42)).await;
            assert_eq!(
                other_blocking_work
                    .expect("blocking pool is starved by idle streams")
                    .unwrap(),
                42
            );
            let file_read =
                tokio::time::timeout(STARVATION_DEADLINE, tokio::fs::read(epub.path())).await;
            assert!(file_read
                .expect("file I/O is starved by idle streams")
                .is_ok());

            let expected = media();
            for (first, stream) in idle {
                let mut body = first.to_vec();
                body.extend(drain(stream).await);
                assert_eq!(body, expected);
            }
        })
        .await
        .expect("idle resource streams blocked the runtime");
    });
}

#[tokio::test]
async fn resource_streams_beyond_the_cap_are_refused_as_busy_until_one_ends() {
    let epub = media_epub();
    let reader = EpubContentReader::with_limits(ReaderLimits {
        concurrent_documents: 1,
        concurrent_streams: 2,
        queue_timeout: Duration::from_millis(200),
        ..ReaderLimits::DEFAULT
    });
    let first = open_stream(&reader, epub.path(), "OEBPS/stored.bin")
        .await
        .unwrap();
    let second = open_stream(&reader, epub.path(), "OEBPS/deflated.bin")
        .await
        .unwrap();

    let refused = open_stream(&reader, epub.path(), "OEBPS/stored.bin").await;
    assert!(
        matches!(
            refused,
            Err(DomainError::ServiceBusy {
                retry_after_seconds: 1
            })
        ),
        "{:?}",
        refused.err()
    );

    drop(first);
    let admitted = open_stream(&reader, epub.path(), "OEBPS/stored.bin")
        .await
        .unwrap();
    assert_eq!(drain(admitted).await, media());
    assert_eq!(drain(second).await, media());
}

#[tokio::test]
async fn documents_above_the_reader_cap_are_refused_as_too_large() {
    let oversized = vec![b'x'; MAX_READER_DOCUMENT_BYTES as usize + 1];
    let epub = epub_with(&[
        ("OEBPS/ch1.xhtml", CompressionMethod::Deflated, &oversized),
        ("OEBPS/big.xhtml", CompressionMethod::Deflated, &oversized),
    ]);
    let reader = EpubContentReader::new();

    let chapter = reader.read_chapter(&stored(epub.path()), 0).await;
    assert!(
        matches!(chapter, Err(DomainError::TooLarge(_))),
        "{:?}",
        chapter.err()
    );
    let resource = reader
        .open_resource(&stored(epub.path()), "OEBPS/big.xhtml")
        .await;
    assert!(
        matches!(resource, Err(DomainError::TooLarge(_))),
        "{:?}",
        resource.err()
    );
}

#[tokio::test]
async fn documents_at_the_reader_cap_still_open() {
    let mut chapter_text = b"<html><body><p>".to_vec();
    chapter_text.resize(MAX_READER_DOCUMENT_BYTES as usize - 18, b'y');
    chapter_text.extend_from_slice(b"</p></body></html>");
    let epub = epub_with(&[(
        "OEBPS/ch1.xhtml",
        CompressionMethod::Deflated,
        &chapter_text,
    )]);
    let reader = EpubContentReader::new();

    let chapter = reader.read_chapter(&stored(epub.path()), 0).await.unwrap();
    assert_eq!(chapter.html_content.len() as u64, MAX_READER_DOCUMENT_BYTES);
    let resource = reader
        .open_resource(&stored(epub.path()), "OEBPS/ch1.xhtml")
        .await
        .unwrap();
    assert_eq!(resource.content.size_bytes(), MAX_READER_DOCUMENT_BYTES);
}

fn stored(path: &std::path::Path) -> domain::StoredEpub {
    domain::StoredEpub {
        file_id: uuid::Uuid::new_v4(),
        content_digest: None,
        local_path: path.to_path_buf(),
    }
}
