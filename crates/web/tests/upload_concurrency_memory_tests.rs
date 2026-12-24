#![cfg(target_os = "linux")]

#[allow(dead_code)]
mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::hostile_packages::{package_document, windows_1252_bytes};
use support::reader_fixtures::epub_with_extra;
use support::TestApp;
use tokio::task::JoinSet;
use tower::ServiceExt;
use zip::CompressionMethod;

const CONCURRENT_UPLOADS: usize = 64;
const PEAK_GROWTH_CEILING_KIB: u64 = 768 * 1024;

fn peak_resident_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap()
}

fn upload_request(epub: &[u8]) -> Request<Body> {
    let boundary = "concurrent-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"inflating.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_uploads_of_an_inflating_windows_1252_package_keep_peak_memory_bounded() {
    let app = TestApp::builder().file_database().build().await;
    let epub = windows_1252_title_filled_epub(4 * 1024 * 1024 - 4096);
    assert!(
        epub.len() < 64 * 1024,
        "the fixture stays a small upload: {} bytes",
        epub.len()
    );
    let requests: Vec<_> = (0..CONCURRENT_UPLOADS)
        .map(|_| upload_request(&epub))
        .collect();
    drop(epub);

    let before = peak_resident_kib();
    let mut uploads = JoinSet::new();
    for request in requests {
        let router = app.router.clone();
        uploads.spawn(async move { router.oneshot(request).await.unwrap().status() });
    }
    let statuses = uploads.join_all().await;
    let growth = peak_resident_kib().saturating_sub(before);

    assert!(
        statuses
            .iter()
            .all(|status| *status == StatusCode::UNPROCESSABLE_ENTITY),
        "{statuses:?}"
    );
    assert!(
        growth < PEAK_GROWTH_CEILING_KIB,
        "{CONCURRENT_UPLOADS} concurrent uploads raised peak resident memory by {} MiB",
        growth / 1024
    );
}

fn windows_1252_title_filled_epub(document_bytes: usize) -> Vec<u8> {
    let empty = package_document("", "", "", "").replacen(
        r#"<?xml version="1.0"?>"#,
        r#"<?xml version="1.0" encoding="windows-1252"?>"#,
        1,
    );
    let title = "\u{20ac}".repeat(document_bytes - empty.len());
    let opf = empty.replacen(
        "<dc:title></dc:title>",
        &format!("<dc:title>{title}</dc:title>"),
        1,
    );
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &windows_1252_bytes(&opf),
    )])
}
