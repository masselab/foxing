mod support;

use axum::body::Body;
use axum::http::header::{ACCEPT, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use support::reader_fixtures::{epub_with_extra, granted_prefix};
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use zip::CompressionMethod;

const BROWSER_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const PERCENT_PICTURE: &[u8] = b"\x89PNG\r\n\x1a\npercent-named picture";
const PLAIN_PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nplain picture";

async fn get(app: &TestApp, uri: &str) -> Response {
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, BROWSER_IMAGE_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn served_picture(app: &TestApp, uri: &str) -> Vec<u8> {
    let response = get(app, uri).await;
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    assert_eq!(response.headers()[CONTENT_TYPE], "image/png", "{uri}");
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

async fn picture_book(app: &TestApp) -> uuid::Uuid {
    upload_epub(
        app,
        epub_with_extra(&[
            (
                "OEBPS/images/50%off.png",
                CompressionMethod::Stored,
                PERCENT_PICTURE,
            ),
            (
                "OEBPS/images/plain.png",
                CompressionMethod::Stored,
                PLAIN_PICTURE,
            ),
        ]),
    )
    .await
}

#[tokio::test]
async fn an_entry_named_with_a_literal_percent_sign_is_served_on_both_reader_routes() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = picture_book(&app).await;
    let granted = granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        let uri = format!("{prefix}images/50%25off.png");
        assert_eq!(served_picture(&app, &uri).await, PERCENT_PICTURE, "{uri}");
    }
}

#[tokio::test]
async fn dot_segments_that_stay_inside_the_archive_resolve_like_manifest_hrefs() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = picture_book(&app).await;
    let granted = granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        for path in [
            "text/../images/plain.png",
            "./images/./plain.png",
            "images/%2E%2E/images/plain.png",
        ] {
            let uri = format!("{prefix}{path}");
            assert_eq!(served_picture(&app, &uri).await, PLAIN_PICTURE, "{uri}");
        }
    }
}

#[tokio::test]
async fn paths_that_escape_the_archive_root_stay_forbidden() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = picture_book(&app).await;
    let granted = granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        for path in [
            "../../images/plain.png",
            "%2E%2E/%2E%2E/plain.png",
            "images/../../../plain.png",
        ] {
            let uri = format!("{prefix}{path}");
            assert_eq!(
                get(&app, &uri).await.status(),
                StatusCode::FORBIDDEN,
                "{uri}"
            );
        }
    }
}
