#![cfg(target_os = "linux")]

mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::reader_fixtures::element_dense_epub;
use support::TestApp;
use tower::ServiceExt;

const PEAK_GROWTH_CEILING_KIB: u64 = 64 * 1024;

fn peak_resident_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap()
}

#[tokio::test]
async fn uploading_an_element_dense_epub_keeps_peak_memory_growth_under_64_mib() {
    let app = TestApp::builder().file_database().build().await;
    let epub = element_dense_epub();
    assert!(
        epub.len() < 64 * 1024,
        "the fixture stays a small upload: {} bytes",
        epub.len()
    );
    let boundary = "dense-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dense.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let request = Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap();
    drop(epub);

    let before = peak_resident_kib();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let growth = peak_resident_kib().saturating_sub(before);

    assert!(
        matches!(
            response.status(),
            StatusCode::CREATED | StatusCode::UNPROCESSABLE_ENTITY
        ),
        "{}",
        response.status()
    );
    assert!(
        growth < PEAK_GROWTH_CEILING_KIB,
        "one upload raised peak resident memory by {} MiB",
        growth / 1024
    );
}
