mod support;

use axum::body::Body;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::reader_fixtures::{epub_with_extra, granted_prefix};
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use zip::CompressionMethod;

const FRAME_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";

struct Frame {
    status: StatusCode,
    content_type: String,
    policy: String,
    nosniff: bool,
    body: String,
}

async fn frame_navigation(app: &TestApp, uri: &str, language: &str) -> Frame {
    let request = Request::builder()
        .uri(uri)
        .header(header::ACCEPT, FRAME_ACCEPT)
        .header("Sec-Fetch-Dest", "iframe")
        .header("Sec-Fetch-Mode", "navigate")
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let header_text = |name| {
        response
            .headers()
            .get(name)
            .map(|value: &axum::http::HeaderValue| value.to_str().unwrap().to_string())
            .unwrap_or_default()
    };
    let status = response.status();
    let content_type = header_text(CONTENT_TYPE);
    let policy = header_text(CONTENT_SECURITY_POLICY);
    let nosniff = header_text(X_CONTENT_TYPE_OPTIONS) == "nosniff";
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap()
    .replace("&#x27;", "'");
    Frame {
        status,
        content_type,
        policy,
        nosniff,
        body,
    }
}

async fn app_with_unreadable_chapter() -> (TestApp, uuid::Uuid) {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[(
            "OEBPS/garbled.xhtml",
            CompressionMethod::Deflated,
            &[0xff, 0xfe, 0xfd],
        )]),
    )
    .await;
    (app, file_id)
}

fn assert_translated_page(
    frame: &Frame,
    expected_status: StatusCode,
    expected: &str,
    foreign: &[&str],
) {
    assert_eq!(frame.status, expected_status, "{}", frame.body);
    assert!(
        frame.content_type.starts_with("text/html"),
        "{}: {}",
        frame.content_type,
        frame.body
    );
    assert!(frame.policy.starts_with("sandbox"), "{}", frame.policy);
    assert!(frame.nosniff);
    assert!(!frame.body.contains("{\"error\""), "{}", frame.body);
    assert!(
        frame.body.contains(expected),
        "missing {expected:?}: {}",
        frame.body
    );
    for text in foreign {
        assert!(!frame.body.contains(text), "{text:?} in {}", frame.body);
    }
}

#[tokio::test]
async fn an_unreadable_chapter_shows_a_translated_page_inside_the_reader_frame() {
    let (app, file_id) = app_with_unreadable_chapter().await;
    let uri = format!("{}garbled.xhtml", granted_prefix(&app, file_id).await);

    let english = frame_navigation(&app, &uri, "en").await;
    assert_translated_page(
        &english,
        StatusCode::UNPROCESSABLE_ENTITY,
        "This chapter cannot be read from the book.",
        &["Ce chapitre"],
    );
    assert!(english.body.contains("lang=\"en\""), "{}", english.body);

    let french = frame_navigation(&app, &uri, "fr").await;
    assert_translated_page(
        &french,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Ce chapitre ne peut pas être lu dans ce livre.",
        &["cannot be read", "This chapter"],
    );
    assert!(french.body.contains("lang=\"fr\""), "{}", french.body);
}

#[tokio::test]
async fn a_chapter_past_the_end_shows_a_translated_page_inside_the_reader_frame() {
    let (app, file_id) = app_with_unreadable_chapter().await;

    for route in ["chapter-html", "chapter"] {
        let uri = format!("/api/books/{file_id}/{route}/99");
        let english = frame_navigation(&app, &uri, "en").await;
        assert_translated_page(
            &english,
            StatusCode::NOT_FOUND,
            "This chapter cannot be found in the book.",
            &["Ce chapitre"],
        );
        let french = frame_navigation(&app, &uri, "fr").await;
        assert_translated_page(
            &french,
            StatusCode::NOT_FOUND,
            "Ce chapitre est introuvable dans ce livre.",
            &["cannot be found"],
        );
    }
}

#[tokio::test]
async fn script_fetches_of_reader_resources_still_get_the_json_error() {
    let (app, file_id) = app_with_unreadable_chapter().await;
    let uri = format!("{}garbled.xhtml", granted_prefix(&app, file_id).await);
    let request = Request::builder()
        .uri(&uri)
        .header(header::ACCEPT, "*/*")
        .header("Sec-Fetch-Dest", "empty")
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        content_type.starts_with("application/json"),
        "{content_type}"
    );
}
