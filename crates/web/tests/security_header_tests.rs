mod support;

use axum::body::Body;
use axum::http::header::{
    ACCEPT, CONTENT_SECURITY_POLICY, LOCATION, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::Router;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const APP_CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data:; frame-ancestors 'self'; base-uri 'self'; form-action 'self'";
const BROWSER_DOCUMENT_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>Text</p></body></html>"#;

async fn fetch(router: &Router, uri: &str, accept: &str) -> (StatusCode, HeaderMap) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, accept)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    (response.status(), response.headers().clone())
}

fn header<'a>(headers: &'a HeaderMap, name: &axum::http::HeaderName) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
}

fn assert_app_headers(uri: &str, status: StatusCode, headers: &HeaderMap, expected: StatusCode) {
    assert_eq!(status, expected, "{uri}");
    assert_eq!(
        header(headers, &CONTENT_SECURITY_POLICY),
        APP_CONTENT_SECURITY_POLICY,
        "{uri}"
    );
    assert_eq!(header(headers, &X_CONTENT_TYPE_OPTIONS), "nosniff", "{uri}");
    assert_eq!(header(headers, &REFERRER_POLICY), "same-origin", "{uri}");
}

#[tokio::test]
async fn app_responses_carry_the_security_headers() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Header Probe", "Probe", CHAPTER)).await;

    for (uri, accept, expected) in [
        ("/".to_string(), BROWSER_DOCUMENT_ACCEPT, StatusCode::OK),
        (
            format!("/reader/{file_id}"),
            BROWSER_DOCUMENT_ACCEPT,
            StatusCode::OK,
        ),
        ("/fragments/books".to_string(), "*/*", StatusCode::OK),
        ("/api/books".to_string(), "application/json", StatusCode::OK),
        (
            "/does-not-exist".to_string(),
            BROWSER_DOCUMENT_ACCEPT,
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/does-not-exist".to_string(),
            "application/json",
            StatusCode::NOT_FOUND,
        ),
        (
            "/reader/not-a-book".to_string(),
            BROWSER_DOCUMENT_ACCEPT,
            StatusCode::BAD_REQUEST,
        ),
        ("/assets/app.css".to_string(), "text/css", StatusCode::OK),
    ] {
        let (status, headers) = fetch(&app.router, &uri, accept).await;
        assert_app_headers(&uri, status, &headers, expected);
    }

    for (uri, expected) in [
        ("/login", StatusCode::OK),
        ("/settings", StatusCode::SEE_OTHER),
    ] {
        let (status, headers) = fetch(&app.anonymous_router, uri, BROWSER_DOCUMENT_ACCEPT).await;
        assert_app_headers(uri, status, &headers, expected);
    }
}

#[tokio::test]
async fn reader_content_keeps_its_own_stricter_policy() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Header Probe", "Probe", CHAPTER)).await;

    let (status, redirect) = fetch(
        &app.router,
        &format!("/api/books/{file_id}/chapter-html/0"),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    let location = header(&redirect, &LOCATION).to_string();

    let (status, headers) = fetch(&app.anonymous_router, &location, BROWSER_DOCUMENT_ACCEPT).await;
    assert_eq!(status, StatusCode::OK, "{location}");
    let policy = header(&headers, &CONTENT_SECURITY_POLICY);
    assert!(policy.starts_with("sandbox allow-same-origin;"), "{policy}");
    assert!(!policy.contains("allow-scripts"), "{policy}");
    assert!(policy.contains("default-src 'none'"), "{policy}");
    assert_eq!(header(&headers, &X_CONTENT_TYPE_OPTIONS), "nosniff");
    assert_eq!(header(&headers, &REFERRER_POLICY), "no-referrer");
    assert_eq!(headers.get_all(CONTENT_SECURITY_POLICY).iter().count(), 1);
}
