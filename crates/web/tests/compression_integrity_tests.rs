mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use sha2::{Digest, Sha256};
use std::io::Write;
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn compressible_epub(title: &str) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer.start_file("META-INF/container.xml", stored).unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    writer.start_file("OEBPS/content.opf", stored).unwrap();
    writer
        .write_all(format!(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Compression Author</dc:creator><dc:identifier id="id">fixture</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).as_bytes())
        .unwrap();
    writer.start_file("OEBPS/ch1.xhtml", stored).unwrap();
    let padding = "<p>All work and no play makes a very compressible chapter.</p>".repeat(4000);
    writer
        .write_all(
            format!("<html xmlns=\"http://www.w3.org/1999/xhtml\"><body>{padding}</body></html>")
                .as_bytes(),
        )
        .unwrap();
    writer.finish().unwrap().into_inner()
}

async fn post_upload(app: &TestApp, bytes: Vec<u8>) -> StatusCode {
    let boundary = "integrity-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"again.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

async fn compress(app: &TestApp, file_id: Uuid) -> StatusCode {
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{file_id}/compress"))
                .header("Accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

async fn recorded_content(app: &TestApp, file_id: Uuid) -> (String, i64, String) {
    sqlx::query_as("SELECT file_path, size_bytes, content_sha256 FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn leftover_temp_files(app: &TestApp) -> Vec<std::path::PathBuf> {
    match std::fs::read_dir(app.dir.path().join("tmp")) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(_) => Vec::new(),
    }
}

#[tokio::test]
async fn compression_records_the_new_digest_so_the_compressed_file_is_a_duplicate() {
    let app = TestApp::builder().file_database().build().await;
    let original = compressible_epub("Compressed Once");
    let file_id = upload_epub(&app, original.clone()).await;

    assert_eq!(compress(&app, file_id).await, StatusCode::OK);

    let (file_path, size_bytes, digest) = recorded_content(&app, file_id).await;
    let on_disk = std::fs::read(app.dir.path().join(&file_path)).unwrap();
    assert!(
        on_disk.len() < original.len(),
        "the file must have been compressed"
    );
    assert_eq!(size_bytes, on_disk.len() as i64);
    assert_eq!(digest, sha256_hex(&on_disk));
    assert_eq!(post_upload(&app, on_disk).await, StatusCode::CONFLICT);
    assert!(
        leftover_temp_files(&app).is_empty(),
        "{:?}",
        leftover_temp_files(&app)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_compressions_of_one_file_all_succeed_and_stay_consistent() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, compressible_epub("Compressed Together")).await;

    let requests: Vec<_> = (0..4)
        .map(|_| {
            let router = app.router.clone();
            tokio::spawn(async move {
                router
                    .oneshot(
                        Request::builder()
                            .method("POST")
                            .uri(format!("/api/books/{file_id}/compress"))
                            .header("Accept", "application/json")
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap()
                    .status()
            })
        })
        .collect();
    for request in requests {
        assert_eq!(request.await.unwrap(), StatusCode::OK);
    }

    let (file_path, size_bytes, digest) = recorded_content(&app, file_id).await;
    let on_disk = std::fs::read(app.dir.path().join(&file_path)).unwrap();
    assert_eq!(size_bytes, on_disk.len() as i64);
    assert_eq!(digest, sha256_hex(&on_disk));
    assert!(
        leftover_temp_files(&app).is_empty(),
        "{:?}",
        leftover_temp_files(&app)
    );
}

#[tokio::test]
async fn compression_into_content_already_in_the_library_is_a_conflict_that_keeps_the_file() {
    let app = TestApp::builder().file_database().build().await;
    let original = compressible_epub("Twin");
    let first = upload_epub(&app, original.clone()).await;
    assert_eq!(compress(&app, first).await, StatusCode::OK);
    let second = upload_epub(&app, original.clone()).await;

    assert_eq!(compress(&app, second).await, StatusCode::CONFLICT);

    let (second_path, size_bytes, digest) = recorded_content(&app, second).await;
    let on_disk = std::fs::read(app.dir.path().join(second_path)).unwrap();
    assert_eq!(
        on_disk, original,
        "a refused compression must leave the file untouched"
    );
    assert_eq!(size_bytes, original.len() as i64);
    assert_eq!(digest, sha256_hex(&original));
    assert!(
        leftover_temp_files(&app).is_empty(),
        "{:?}",
        leftover_temp_files(&app)
    );
}
