mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const OVERSIZED_JSON_BYTES: usize = 200 * 1024;

async fn post_json(app: &TestApp, uri: &str, body: String) -> StatusCode {
    post_json_through(&app.anonymous_router, uri, body).await
}

async fn post_json_through(router: &axum::Router, uri: &str, body: String) -> StatusCode {
    router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("Content-Type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn auth_routes_reject_oversized_bodies() {
    let app = TestApp::new().await;
    let padding = "a".repeat(OVERSIZED_JSON_BYTES);
    for (router, uri) in [
        (&app.anonymous_router, "/api/auth/login"),
        (&app.router, "/api/auth/register"),
    ] {
        let status = post_json_through(
            router,
            uri,
            format!("{{\"username\":\"{padding}\",\"password\":\"x\"}}"),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::PAYLOAD_TOO_LARGE,
            "{uri} must cap request bodies"
        );
    }
}

#[tokio::test]
async fn normal_login_bodies_still_reach_the_handler() {
    let app = TestApp::new().await;
    let status = post_json(
        &app,
        "/api/auth/login",
        "{\"username\":\"nobody\",\"password\":\"wrong-password\"}".to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn ebook_uploads_keep_their_large_body_limit() {
    let app = TestApp::new().await;
    let filler: String = (0..90_000).map(|n| format!("{n:x} ")).collect();
    let epub = minimal_epub(
        "Large Volume",
        "Big Writer",
        &format!("<html><body><p>{filler}</p></body></html>"),
    );
    assert!(
        epub.len() > 64 * 1024,
        "fixture must exceed the default limit, got {} bytes",
        epub.len()
    );
    upload_epub(&app, epub).await;
}
