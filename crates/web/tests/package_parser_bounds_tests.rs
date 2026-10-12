mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::time::{Duration, Instant};
use support::hostile_packages::{attribute_entity_epub, namespace_epub, text_entity_epub};
use support::TestApp;
use tower::ServiceExt;

const PEAK_GROWTH_CEILING_KIB: u64 = 32 * 1024;
const REFUSAL_DEADLINE: Duration = Duration::from_secs(1);

fn peak_resident_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap()
}

fn upload_request(epub: &[u8]) -> Request<Body> {
    let boundary = "hostile-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hostile.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn hostile_package_files_are_refused_quickly_and_within_a_small_memory_budget() {
    let app = TestApp::builder().file_database().build().await;
    let mebibyte = 1024 * 1024;
    let fixtures = [
        ("text entity", text_entity_epub(mebibyte, 64)),
        ("attribute entity", attribute_entity_epub(mebibyte, 64, 1)),
        ("namespaces", namespace_epub(1_000, 10_000)),
    ];
    for (name, epub) in fixtures {
        assert!(epub.len() < 64 * 1024, "{name}: the fixture stays a small upload: {} bytes", epub.len());
        let request = upload_request(&epub);
        drop(epub);

        let before = peak_resident_kib();
        let started = Instant::now();
        let response = app.router.clone().oneshot(request).await.unwrap();
        let elapsed = started.elapsed();
        let growth = peak_resident_kib() - before;

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY, "{name}");
        assert!(elapsed < REFUSAL_DEADLINE, "{name}: refused after {elapsed:?}");
        assert!(growth < PEAK_GROWTH_CEILING_KIB, "{name}: peak resident memory grew by {} MiB", growth / 1024);
    }
}
