#![cfg(target_os = "linux")]

#[allow(dead_code)]
mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use std::future::Future;
use std::time::{Duration, Instant};
use support::calibre_library::{calibre_library_zip, calibre_upload_request, CalibreBook};
use support::hostile_packages::{
    attribute_entity_epub, described_epub, namespace_epub, package_document, parameter_entity_epub,
    text_entity_epub, windows_1252_bytes,
};
use support::reader_fixtures::epub_with_extra;
use support::reader_fixtures::replace_stored_book;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use zip::CompressionMethod;

const PEAK_GROWTH_CEILING_KIB: u64 = 32 * 1024;
const REFUSAL_DEADLINE: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(5)
} else {
    Duration::from_secs(1)
};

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
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap()
}

async fn within_budget(name: &str, request: impl Future<Output = Response>) -> Response {
    let before = peak_resident_kib();
    let started = Instant::now();
    let response = request.await;
    let elapsed = started.elapsed();
    let growth = peak_resident_kib().saturating_sub(before);
    assert!(
        elapsed < REFUSAL_DEADLINE,
        "{name}: answered after {elapsed:?}"
    );
    assert!(
        growth < PEAK_GROWTH_CEILING_KIB,
        "{name}: peak resident memory grew by {} MiB",
        growth / 1024
    );
    response
}

async fn body_text(response: Response) -> String {
    String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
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
        ("parameter entities, depth 8", parameter_entity_epub(8)),
        ("parameter entities, depth 10", parameter_entity_epub(10)),
        ("parameter entities, depth 11", parameter_entity_epub(11)),
        (
            "document full of named entities",
            entity_filled_epub(4 * mebibyte - 4096),
        ),
    ];
    for (name, epub) in fixtures {
        assert!(
            epub.len() < 64 * 1024,
            "{name}: the fixture stays a small upload: {} bytes",
            epub.len()
        );
        let request = upload_request(&epub);
        drop(epub);

        let response = within_budget(name, async {
            app.router.clone().oneshot(request).await.unwrap()
        })
        .await;

        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{name}"
        );
        if name == "document full of named entities" {
            assert!(
                body_text(response)
                    .await
                    .contains("Book description is longer than 65536 characters"),
                "{name}"
            );
        }
    }

    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Stored Book",
            "Stored Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    replace_stored_book(&app, file_id, &parameter_entity_epub(11)).await;
    for route in ["chapter", "chapter-html"] {
        let request = Request::builder()
            .uri(format!("/api/books/{file_id}/{route}/0"))
            .body(Body::empty())
            .unwrap();
        let response = within_budget(route, async {
            app.router.clone().oneshot(request).await.unwrap()
        })
        .await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{route}"
        );
        assert!(
            body_text(response)
                .await
                .contains("declares a DOCTYPE with an internal subset"),
            "{route}"
        );
    }

    let library = calibre_library_zip(&[
        CalibreBook {
            title: "Bomb Depth 8",
            authors: &["Library Author"],
            epub: parameter_entity_epub(8),
        },
        CalibreBook {
            title: "Bomb Depth 11",
            authors: &["Library Author"],
            epub: parameter_entity_epub(11),
        },
    ])
    .await;
    let response = within_budget("calibre import", async {
        app.router
            .clone()
            .oneshot(calibre_upload_request(&library))
            .await
            .unwrap()
    })
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let report: serde_json::Value = serde_json::from_str(&body_text(response).await).unwrap();
    assert_eq!(report["books_imported"], 0, "{report}");
    assert_eq!(report["books_skipped"], 2, "{report}");
    assert!(
        report["errors"]
            .to_string()
            .contains("declares a DOCTYPE with an internal subset"),
        "{report}"
    );
}

#[tokio::test]
async fn an_overlong_metadata_field_is_refused_before_the_rest_of_the_package_is_read() {
    let app = TestApp::builder().file_database().build().await;
    let fields = [
        (
            "title",
            4 * 512 + 1,
            "Book title is longer than 512 characters",
        ),
        (
            "creator",
            4 * 1024 + 1,
            "Author byline is longer than 1024 characters",
        ),
        (
            "description",
            4 * 65_536 + 1,
            "Book description is longer than 65536 characters",
        ),
    ];
    for (element, euro_signs, refusal) in fields {
        let request = upload_request(&windows_1252_overlong_field_then_broken_epub(
            element, euro_signs,
        ));

        let response = within_budget(element, async {
            app.router.clone().oneshot(request).await.unwrap()
        })
        .await;

        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{element}"
        );
        let body = body_text(response).await;
        assert!(body.contains(refusal), "{element}: {body}");
        assert!(!body.contains("undeclared"), "{element}: {body}");
    }
}

fn entity_filled_epub(document_bytes: usize) -> Vec<u8> {
    let empty = package_document("", "", "Entity Filled", "");
    let references = (document_bytes - empty.len() - "<dc:description></dc:description>".len())
        / "&nbsp;x".len();
    described_epub("Entity Filled", &"&nbsp;x".repeat(references))
}

fn windows_1252_overlong_field_then_broken_epub(element: &str, euro_signs: usize) -> Vec<u8> {
    let overlong = format!(
        "<dc:{element}>{}&undeclared;</dc:{element}>",
        "\u{20ac}".repeat(euro_signs)
    );
    let opf = package_document("", "", "Overlong Field", "")
        .replacen(
            r#"<?xml version="1.0"?>"#,
            r#"<?xml version="1.0" encoding="windows-1252"?>"#,
            1,
        )
        .replacen("<dc:title>", &format!("{overlong}<dc:title>"), 1);
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &windows_1252_bytes(&opf),
    )])
}
