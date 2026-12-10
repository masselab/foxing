mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Write};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><audio src="clip.mp3"></audio></body></html>"#;

fn media_bytes() -> Vec<u8> {
    (0..=255u8).cycle().take(4096).collect()
}

fn epub_with_media() -> Vec<u8> {
    epub_with_entry(media_bytes(), zip::CompressionMethod::Stored)
}

fn epub_with_entry(media: Vec<u8>, method: zip::CompressionMethod) -> Vec<u8> {
    let base = minimal_epub("Range Probe", "Sound Author", CHAPTER);
    let mut source = ZipArchive::new(Cursor::new(base)).unwrap();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        writer.start_file(name, options).unwrap();
        writer.write_all(&content).unwrap();
    }
    writer
        .start_file(
            "OEBPS/clip.mp3",
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
    writer.write_all(&media).unwrap();
    writer.finish().unwrap().into_inner()
}

async fn fetch(
    app: &TestApp,
    uri: &str,
    range: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut request = Request::builder().uri(uri);
    if let Some(range) = range {
        request = request.header("Range", range);
    }
    let response = app
        .router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, body)
}

async fn granted_prefix(app: &TestApp, file_id: uuid::Uuid) -> String {
    let (status, headers, _) =
        fetch(app, &format!("/api/books/{file_id}/chapter-html/0"), None).await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    let location = headers.get("location").unwrap().to_str().unwrap();
    location.trim_end_matches("ch1.xhtml").to_string()
}

#[tokio::test]
async fn reader_media_resources_honour_byte_ranges_on_both_routes() {
    let app = TestApp::new().await;
    let file_id = upload_epub(&app, epub_with_media()).await;
    let media = media_bytes();
    let granted = format!("{}clip.mp3", granted_prefix(&app, file_id).await);
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/clip.mp3");

    for uri in [granted.as_str(), authenticated.as_str()] {
        let (status, headers, body) = fetch(&app, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(headers.get("accept-ranges").unwrap(), "bytes");
        assert_eq!(body, media);

        let (status, headers, body) = fetch(&app, uri, Some("bytes=100-199")).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT, "{uri}");
        assert_eq!(headers.get("content-range").unwrap(), "bytes 100-199/4096");
        assert_eq!(body, media[100..200]);

        let (status, _, body) = fetch(&app, uri, Some("bytes=-10")).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(body, media[4086..]);

        let (status, headers, _) = fetch(&app, uri, Some("bytes=5000-")).await;
        assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(headers.get("content-range").unwrap(), "bytes */4096");
    }
}

#[tokio::test]
async fn styled_chapter_documents_ignore_ranges() {
    let app = TestApp::new().await;
    let file_id = upload_epub(&app, epub_with_media()).await;
    let (status, headers, body) = fetch(
        &app,
        &format!("/api/books/{file_id}/content/OEBPS/ch1.xhtml"),
        Some("bytes=0-9"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("accept-ranges").is_none());
    assert!(body.len() > 10);
}

const LARGE_MEDIA_BYTES: usize = 6 * 1024 * 1024 + 4321;

fn large_media() -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    (0..LARGE_MEDIA_BYTES)
        .map(|index| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if index % 3 == 0 {
                b'a' + (state % 4) as u8
            } else {
                (state >> 24) as u8
            }
        })
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[tokio::test]
async fn large_media_entries_stream_exact_slices_for_every_storage_method() {
    let media = large_media();
    let last = media.len() - 1;
    let windows = [
        (0, 15),
        (65_530, 65_545),
        (1_048_575, 3_145_729),
        (last - 99_999, last),
    ];
    for method in [
        zip::CompressionMethod::Deflated,
        zip::CompressionMethod::Stored,
    ] {
        let app = TestApp::new().await;
        let file_id = upload_epub(&app, epub_with_entry(media.clone(), method)).await;
        let uri = format!("/api/books/{file_id}/content/OEBPS/clip.mp3");

        let (status, headers, body) = fetch(&app, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{method:?}");
        assert_eq!(
            headers.get("content-length").unwrap(),
            media.len().to_string().as_str()
        );
        assert_eq!(sha256(&body), sha256(&media), "{method:?} full body");

        for (start, end) in windows {
            let (status, headers, body) =
                fetch(&app, &uri, Some(&format!("bytes={start}-{end}"))).await;
            assert_eq!(
                status,
                StatusCode::PARTIAL_CONTENT,
                "{method:?} {start}-{end}"
            );
            assert_eq!(
                headers.get("content-range").unwrap(),
                format!("bytes {start}-{end}/{}", media.len()).as_str()
            );
            assert_eq!(
                headers.get("content-length").unwrap(),
                (end - start + 1).to_string().as_str()
            );
            assert_eq!(
                sha256(&body),
                sha256(&media[start..=end]),
                "{method:?} {start}-{end}"
            );
        }
    }
}
