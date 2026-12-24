#[allow(dead_code)]
mod support;

use axum::body::Body;
use axum::http::header::ACCEPT;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::reader::{PackageCacheLimits, ReaderLimits};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use support::reader_fixtures::{epub_with_extra, SMALL_CHAPTER};
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use web::reader_limits::ReaderQuotas;
use zip::CompressionMethod;

struct LiveHeapBlocks;

static LIVE_HEAP_BYTES: AtomicI64 = AtomicI64::new(0);

fn glibc_chunk_bytes(requested: usize) -> i64 {
    let chunk = if requested >= 128 * 1024 {
        (requested + 16).next_multiple_of(4096)
    } else {
        (requested + 8).next_multiple_of(16).max(32)
    };
    chunk as i64
}

unsafe impl GlobalAlloc for LiveHeapBlocks {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let block = unsafe { System.alloc(layout) };
        if !block.is_null() {
            LIVE_HEAP_BYTES.fetch_add(glibc_chunk_bytes(layout.size()), Ordering::Relaxed);
        }
        block
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let block = unsafe { System.alloc_zeroed(layout) };
        if !block.is_null() {
            LIVE_HEAP_BYTES.fetch_add(glibc_chunk_bytes(layout.size()), Ordering::Relaxed);
        }
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        unsafe { System.dealloc(block, layout) };
        LIVE_HEAP_BYTES.fetch_sub(glibc_chunk_bytes(layout.size()), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let moved = unsafe { System.realloc(block, layout, new_size) };
        if !moved.is_null() {
            LIVE_HEAP_BYTES.fetch_add(
                glibc_chunk_bytes(new_size) - glibc_chunk_bytes(layout.size()),
                Ordering::Relaxed,
            );
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: LiveHeapBlocks = LiveHeapBlocks;

const BROWSER_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nmeasured package picture";
const CACHE_BUDGET_BYTES: u64 = 16 * 1024 * 1024;
const UNCOUNTED_MARGIN_BYTES: i64 = 2 * 1024 * 1024;
const ITEMS_PER_PACKAGE: usize = 28_700;
const PACKAGES: usize = 10;

fn package_with_items(title: &str, items: usize) -> Vec<u8> {
    let mut manifest = String::with_capacity(items * 64);
    manifest.push_str(r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>"#);
    for index in 0..items {
        manifest.push_str(&format!(
            r#"<item id="i{index}" href="p/{index}.png" media-type="image/png"/>"#
        ));
    }
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Memory Author</dc:creator><dc:identifier id="id">{title}</dc:identifier><dc:language>en</dc:language></metadata><manifest>{manifest}</manifest><spine><itemref idref="ch1"/></spine></package>"#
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
            SMALL_CHAPTER.as_bytes(),
        ),
        ("OEBPS/p/7.png", CompressionMethod::Stored, PICTURE),
    ])
}

async fn read_picture(app: &TestApp, file_id: uuid::Uuid) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/books/{file_id}/content/OEBPS/p/7.png"))
                .header(ACCEPT, BROWSER_IMAGE_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .as_ref(),
        PICTURE
    );
}

#[tokio::test]
async fn a_full_package_cache_keeps_its_heap_within_the_configured_budget() {
    let packages = PackageCacheLimits {
        max_packages: 64,
        max_bytes: CACHE_BUDGET_BYTES,
    };
    let quotas = ReaderQuotas {
        archive: ReaderLimits {
            packages,
            queue_timeout: Duration::from_secs(60),
            ..ReaderQuotas::DEFAULT.archive
        },
        ..ReaderQuotas::DEFAULT
    };
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(quotas)
        .build()
        .await;
    let warm_up = upload_epub(&app, package_with_items("Warm Up Book", 1)).await;
    let mut books = Vec::new();
    for index in 0..PACKAGES {
        books.push(
            upload_epub(
                &app,
                package_with_items(&format!("Measured Book {index}"), ITEMS_PER_PACKAGE),
            )
            .await,
        );
    }
    read_picture(&app, warm_up).await;
    let counted_before = app.state.content_reader.package_cache_usage().bytes;
    let live_before = LIVE_HEAP_BYTES.load(Ordering::Relaxed);

    for file_id in &books {
        read_picture(&app, *file_id).await;
    }

    let live_growth = LIVE_HEAP_BYTES.load(Ordering::Relaxed) - live_before;
    let usage = app.state.content_reader.package_cache_usage();
    let counted_growth = usage.bytes as i64 - counted_before as i64;
    assert_eq!(usage.parses, PACKAGES as u64 + 1, "{usage:?}");
    assert!(
        usage.packages >= 4,
        "the cache must hold several large packages: {usage:?}"
    );
    assert!(
        usage.packages < PACKAGES + 1,
        "the cache must have evicted packages: {usage:?}"
    );
    assert!(usage.bytes <= CACHE_BUDGET_BYTES, "{usage:?}");
    assert!(
        live_growth <= counted_growth + UNCOUNTED_MARGIN_BYTES,
        "cached packages hold {live_growth} heap bytes but the cache counts {counted_growth}: {usage:?}"
    );
    assert!(
        live_growth <= CACHE_BUDGET_BYTES as i64 + UNCOUNTED_MARGIN_BYTES,
        "cached packages hold {live_growth} heap bytes for a {CACHE_BUDGET_BYTES} byte budget: {usage:?}"
    );
}
