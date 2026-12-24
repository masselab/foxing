#![cfg(target_os = "linux")]

#[allow(dead_code)]
mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::reader_fixtures::epub_with_extra;
use support::TestApp;
use tower::ServiceExt;
use zip::CompressionMethod;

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

fn element_dense_epub() -> Vec<u8> {
    let budget = 4 * 1024 * 1024 - 4096;
    let opf_head = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Dense Probe</dc:title><dc:creator>Dense Author</dc:creator><dc:identifier id="id">dense</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx"><itemref idref="ch1"/></spine><x>"#;
    let opf_tail = "</x></package>";
    let ncx_head = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head></head><docTitle><text>t</text></docTitle><navMap>"#;
    let ncx_tail = "</navMap></ncx>";
    let dense = |head: &str, tail: &str| {
        let elements = (budget - head.len() - tail.len()) / 4;
        format!("{head}{}{tail}", "<a/>".repeat(elements))
    };
    let opf = dense(opf_head, opf_tail);
    let ncx = dense(ncx_head, ncx_tail);
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        ("OEBPS/toc.ncx", CompressionMethod::Deflated, ncx.as_bytes()),
    ])
}
