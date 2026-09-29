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
    let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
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
    assert_eq!(content_type.as_deref(), Some("text/javascript; charset=utf-8"));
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
