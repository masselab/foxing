mod support;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;

const WASM_MAGIC: &[u8] = b"\0asm\x01\0\0\0";

async fn fetch(app: &TestApp, uri: &str) -> (StatusCode, Option<String>, Vec<u8>) {
    let response = app
        .anonymous_router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_string());
    assert!(status != StatusCode::OK || response.headers().contains_key(CACHE_CONTROL));
    let body = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, content_type, body)
}

fn publish_bundle(app: &TestApp) {
    let islands_dir = app.dir.path().join("islands-pkg");
    std::fs::create_dir_all(&islands_dir).unwrap();
    std::fs::write(islands_dir.join("boot.js"), "export const ready = true;").unwrap();
    std::fs::write(islands_dir.join("islands_bg.wasm"), WASM_MAGIC).unwrap();
    std::fs::write(islands_dir.join("notes.txt"), "not an island asset").unwrap();
    std::fs::write(islands_dir.join(".hidden.js"), "secret").unwrap();
    std::fs::write(app.dir.path().join("outside.js"), "outside").unwrap();
}

#[tokio::test]
async fn island_bundle_is_public_and_typed_by_extension() {
    let app = TestApp::new().await;
    publish_bundle(&app);

    let (status, content_type, body) = fetch(&app, "/islands/boot.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        content_type.as_deref(),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(body, b"export const ready = true;");

    let (status, content_type, body) = fetch(&app, "/islands/islands_bg.wasm").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("application/wasm"));
    assert_eq!(body, WASM_MAGIC);
}

#[tokio::test]
async fn island_route_only_serves_plain_bundle_files() {
    let app = TestApp::new().await;
    publish_bundle(&app);

    for uri in [
        "/islands/missing.js",
        "/islands/notes.txt",
        "/islands/.hidden.js",
        "/islands/..%2Foutside.js",
        "/islands/%2E%2E%2Foutside.js",
        "/islands/sub%2Fboot.js",
        "/islands/boot.js%00.txt",
    ] {
        let (status, _, _) = fetch(&app, uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri} must not be served");
    }
}

#[tokio::test]
async fn missing_bundle_directory_answers_not_found() {
    let app = TestApp::new().await;
    let (status, _, _) = fetch(&app, "/islands/boot.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

async fn fetch_with(
    app: &TestApp,
    uri: &str,
    headers: &[(&str, &str)],
) -> axum::http::Response<Body> {
    let mut builder = Request::builder().uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    app.anonymous_router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn island_assets_support_conditional_requests() {
    let app = TestApp::new().await;
    publish_bundle(&app);

    let first = fetch_with(&app, "/islands/islands_bg.wasm", &[]).await;
    assert_eq!(first.status(), StatusCode::OK);
    let tag = first
        .headers()
        .get("etag")
        .expect("etag present")
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(first.headers().get(CACHE_CONTROL).unwrap(), "no-cache");

    let revalidated =
        fetch_with(&app, "/islands/islands_bg.wasm", &[("if-none-match", &tag)]).await;
    assert_eq!(revalidated.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        revalidated.headers().get("etag").unwrap().to_str().unwrap(),
        tag
    );
    let body = revalidated.into_body().collect().await.unwrap().to_bytes();
    assert!(body.is_empty());

    let stale = fetch_with(
        &app,
        "/islands/islands_bg.wasm",
        &[("if-none-match", "\"stale\"")],
    )
    .await;
    assert_eq!(stale.status(), StatusCode::OK);
}

#[tokio::test]
async fn island_assets_serve_precompressed_gzip_only_to_clients_that_accept_it() {
    let app = TestApp::new().await;
    publish_bundle(&app);
    let islands_dir = app.dir.path().join("islands-pkg");
    std::fs::write(islands_dir.join("islands_bg.wasm.gz"), b"gzip-bytes").unwrap();

    let plain = fetch_with(&app, "/islands/islands_bg.wasm", &[]).await;
    assert_eq!(plain.status(), StatusCode::OK);
    assert!(plain.headers().get("content-encoding").is_none());
    assert_eq!(plain.headers().get("vary").unwrap(), "Accept-Encoding");
    let plain_tag = plain
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    let compressed = fetch_with(
        &app,
        "/islands/islands_bg.wasm",
        &[("accept-encoding", "br, gzip;q=0.8")],
    )
    .await;
    assert_eq!(compressed.status(), StatusCode::OK);
    assert_eq!(
        compressed.headers().get("content-encoding").unwrap(),
        "gzip"
    );
    assert_eq!(
        compressed.headers().get(CONTENT_TYPE).unwrap(),
        "application/wasm"
    );
    assert_ne!(
        compressed.headers().get("etag").unwrap().to_str().unwrap(),
        plain_tag
    );
    let body = compressed.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"gzip-bytes");

    let (status, _, _) = fetch(&app, "/islands/islands_bg.wasm.gz").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
