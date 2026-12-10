mod support;

use axum::body::Body;
use axum::http::header::ACCEPT;
use axum::http::{Request, StatusCode};
use futures_util::future::join_all;
use http_body_util::BodyExt;
use infrastructure::reader::{PackageCacheLimits, ReaderLimits};
use std::time::Duration;
use support::reader_fixtures::{epub_with_extra, SMALL_CHAPTER};
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use web::reader_limits::ReaderQuotas;
use zip::CompressionMethod;

const BROWSER_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\ncached package picture";
const LARGE_PACKAGE_ITEMS: usize = 60_000;
const CONCURRENT_IMAGE_REQUESTS: usize = 32;

fn package_with_items(title: &str, items: usize) -> Vec<u8> {
    let mut manifest = String::with_capacity(items * 64);
    manifest.push_str(r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>"#);
    for index in 0..items {
        manifest.push_str(&format!(
            r#"<item id="i{index}" href="p/{index}.png" media-type="image/png"/>"#
        ));
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Cache Author</dc:creator><dc:identifier id="id">{title}</dc:identifier><dc:language>en</dc:language></metadata><manifest>{manifest}</manifest><spine><itemref idref="ch1"/></spine></package>"#
    );
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        (
            "OEBPS/ch1.xhtml",
            CompressionMethod::Stored,
            SMALL_CHAPTER.repeat(64).as_bytes(),
        ),
        ("OEBPS/p/7.png", CompressionMethod::Stored, PICTURE),
    ])
}

fn quotas(queue_timeout: Duration, packages: PackageCacheLimits) -> ReaderQuotas {
    ReaderQuotas {
        archive: ReaderLimits {
            concurrent_documents: 4,
            concurrent_streams: 256,
            queue_timeout,
            packages,
        },
        streams_per_client: 2 * CONCURRENT_IMAGE_REQUESTS,
        ..ReaderQuotas::DEFAULT
    }
}

async fn reader_app(queue_timeout: Duration, packages: PackageCacheLimits) -> TestApp {
    TestApp::builder()
        .file_database()
        .reader_quotas(quotas(queue_timeout, packages))
        .build()
        .await
}

async fn fetch(app: &TestApp, uri: &str) -> (StatusCode, Vec<u8>) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, BROWSER_IMAGE_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    (
        status,
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
}

fn picture_uri(file_id: uuid::Uuid) -> String {
    format!("/api/books/{file_id}/content/OEBPS/p/7.png")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_image_requests_on_a_large_package_parse_it_once_and_are_all_served() {
    let queue_timeout = if cfg!(debug_assertions) {
        Duration::from_secs(1)
    } else {
        Duration::from_millis(250)
    };
    let app = reader_app(queue_timeout, PackageCacheLimits::DEFAULT).await;
    let epub = package_with_items("Large Manifest", LARGE_PACKAGE_ITEMS);
    let file_id = upload_epub(&app, epub).await;
    let uri = picture_uri(file_id);

    let responses = join_all((0..CONCURRENT_IMAGE_REQUESTS).map(|_| fetch(&app, &uri))).await;

    for (status, body) in &responses {
        assert_eq!(*status, StatusCode::OK, "{}", String::from_utf8_lossy(body));
        assert_eq!(body.as_slice(), PICTURE);
    }
    assert_eq!(app.state.content_reader.package_cache_usage().parses, 1);
    let (status, _) = fetch(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(app.state.content_reader.package_cache_usage().parses, 1);
}

#[tokio::test]
async fn the_cache_evicts_the_least_recent_package_to_stay_within_its_byte_bound() {
    let max_bytes = 512 * 1024;
    let app = reader_app(
        Duration::from_secs(30),
        PackageCacheLimits {
            max_packages: 64,
            max_bytes,
        },
    )
    .await;
    let mut books = Vec::new();
    for index in 0..12 {
        books.push(
            upload_epub(
                &app,
                package_with_items(&format!("Distinct Book {index}"), 2_000),
            )
            .await,
        );
    }

    for (read, file_id) in books.iter().enumerate() {
        let (status, body) = fetch(&app, &picture_uri(*file_id)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, PICTURE);
        let usage = app.state.content_reader.package_cache_usage();
        assert!(
            usage.bytes <= max_bytes,
            "after {} books: {usage:?}",
            read + 1
        );
        assert!(usage.bytes > 0, "after {} books: {usage:?}", read + 1);
        assert_eq!(usage.parses, read as u64 + 1);
    }
    let usage = app.state.content_reader.package_cache_usage();
    assert!(usage.packages < books.len(), "{usage:?}");

    fetch(&app, &picture_uri(books[books.len() - 1])).await;
    assert_eq!(
        app.state.content_reader.package_cache_usage().parses,
        books.len() as u64
    );
    fetch(&app, &picture_uri(books[0])).await;
    assert_eq!(
        app.state.content_reader.package_cache_usage().parses,
        books.len() as u64 + 1
    );
}

#[tokio::test]
async fn a_package_larger_than_the_byte_bound_is_served_without_being_kept() {
    let app = reader_app(
        Duration::from_secs(30),
        PackageCacheLimits {
            max_packages: 64,
            max_bytes: 64 * 1024,
        },
    )
    .await;
    let file_id = upload_epub(&app, package_with_items("Too Large To Keep", 4_000)).await;

    for attempt in 1..=2 {
        let (status, body) = fetch(&app, &picture_uri(file_id)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, PICTURE);
        let usage = app.state.content_reader.package_cache_usage();
        assert_eq!((usage.packages, usage.bytes, usage.parses), (0, 0, attempt));
    }
}

#[tokio::test]
async fn compressing_a_book_invalidates_its_cached_package() {
    let app = reader_app(Duration::from_secs(30), PackageCacheLimits::DEFAULT).await;
    let file_id = upload_epub(&app, package_with_items("Compressed Later", 100)).await;
    let uri = picture_uri(file_id);

    for _ in 0..2 {
        assert_eq!(fetch(&app, &uri).await, (StatusCode::OK, PICTURE.to_vec()));
    }
    assert_eq!(app.state.content_reader.package_cache_usage().parses, 1);

    let compressed = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{file_id}/compress"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(compressed.status(), StatusCode::OK);
    let summary: serde_json::Value =
        serde_json::from_slice(&compressed.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert!(summary["bytes_saved"].as_u64().unwrap() > 0, "{summary}");

    for _ in 0..2 {
        assert_eq!(fetch(&app, &uri).await, (StatusCode::OK, PICTURE.to_vec()));
    }
    let usage = app.state.content_reader.package_cache_usage();
    assert_eq!((usage.packages, usage.parses), (1, 2), "{usage:?}");
}
