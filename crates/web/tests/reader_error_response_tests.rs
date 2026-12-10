mod support;

use axum::body::Body;
use axum::http::header::{CONTENT_SECURITY_POLICY, X_CONTENT_TYPE_OPTIONS};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::Router;
use domain::MAX_READER_DOCUMENT_BYTES;
use http_body_util::BodyExt;
use support::reader_fixtures::{epub_with_extra, granted_prefix, replace_stored_book};
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use zip::CompressionMethod;

const MARKER: &str = "zqxmarker";

async fn send(router: &Router, uri: &str) -> Response {
    router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn assert_hardened_error(router: &Router, uri: &str, expected: StatusCode) {
    let response = send(router, uri).await;
    assert_eq!(response.status(), expected, "{uri}");
    let policy = response
        .headers()
        .get(CONTENT_SECURITY_POLICY)
        .unwrap_or_else(|| panic!("{uri} answered {expected} without a content policy"))
        .to_str()
        .unwrap()
        .to_string();
    assert!(policy.starts_with("sandbox"), "{uri}: {policy}");
    assert_eq!(
        response
            .headers()
            .get(X_CONTENT_TYPE_OPTIONS)
            .map(|v| v.as_bytes()),
        Some(&b"nosniff"[..]),
        "{uri}"
    );
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&body).to_ascii_lowercase();
    assert!(
        !text.contains(MARKER),
        "{uri} echoed the requested path: {text}"
    );
    assert!(
        !text.contains("oebps"),
        "{uri} echoed an archive path: {text}"
    );
}

#[tokio::test]
async fn reader_content_errors_carry_the_sandbox_headers_and_never_echo_the_requested_path() {
    let app = TestApp::builder().file_database().build().await;
    let oversized_name = format!("OEBPS/{MARKER}-big.xhtml");
    let invalid_name = format!("OEBPS/{MARKER}-bad.xhtml");
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[
            (
                oversized_name.as_str(),
                CompressionMethod::Deflated,
                b"<p>small</p>",
            ),
            (
                invalid_name.as_str(),
                CompressionMethod::Deflated,
                &[0xff, 0xfe, 0xfd],
            ),
        ]),
    )
    .await;
    let oversized = vec![b'x'; MAX_READER_DOCUMENT_BYTES as usize + 1];
    replace_stored_book(
        &app,
        file_id,
        &epub_with_extra(&[
            (
                oversized_name.as_str(),
                CompressionMethod::Deflated,
                &oversized,
            ),
            (
                invalid_name.as_str(),
                CompressionMethod::Deflated,
                &[0xff, 0xfe, 0xfd],
            ),
        ]),
    )
    .await;
    let granted = granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        let cases = [
            (
                format!("{prefix}{MARKER}-missing.xhtml"),
                StatusCode::NOT_FOUND,
            ),
            (
                format!("{prefix}{MARKER}-big.xhtml"),
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
            (
                format!("{prefix}{MARKER}-bad.xhtml"),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (format!("{prefix}../{MARKER}.css"), StatusCode::NOT_FOUND),
            (format!("{prefix}../../{MARKER}.css"), StatusCode::FORBIDDEN),
            (
                format!("{prefix}%2E%2E/%2E%2E/{MARKER}.css"),
                StatusCode::FORBIDDEN,
            ),
            (format!("{prefix}{MARKER}%zz.css"), StatusCode::NOT_FOUND),
            (format!("{prefix}{MARKER}%ff.css"), StatusCode::BAD_REQUEST),
        ];
        for (uri, expected) in cases {
            assert_hardened_error(&app.router, &uri, expected).await;
        }
    }

    let grant = granted
        .trim_start_matches("/reader-content/")
        .split('/')
        .next()
        .unwrap();
    assert_hardened_error(
        &app.router,
        &format!("/reader-content/{grant}/{MARKER}/ch1.xhtml"),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_hardened_error(
        &app.anonymous_router,
        &format!("/reader-content/{MARKER}.1.sig/dark.18/OEBPS/ch1.xhtml"),
        StatusCode::FORBIDDEN,
    )
    .await;
    assert_hardened_error(
        &app.anonymous_router,
        &format!("/api/books/{file_id}/content/OEBPS/{MARKER}.css"),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    assert_hardened_error(
        &app.router,
        &format!("/api/books/{MARKER}/content/OEBPS/ch1.xhtml"),
        StatusCode::BAD_REQUEST,
    )
    .await;
}
