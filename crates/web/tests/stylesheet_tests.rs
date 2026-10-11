mod support;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::assets::APP_CSS;

const STYLESHEET_LINK: &str = "<link rel=\"stylesheet\" href=\"/assets/app.css\"";
const TOKEN_DECLARATION: &str = "--md-sys-color-surface-container-highest:";
const DESKTOP_GRID_COLUMNS: &str = "grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));";
const MOBILE_GRID_COLUMNS: &str = "grid-template-columns: repeat(2, minmax(min(140px, 100%), 1fr));";

async fn fetch(router: &Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn shared_stylesheet_is_served_publicly_as_cacheable_css() {
    let app = TestApp::new().await;

    let (status, headers, body) = fetch(&app.anonymous_router, "/assets/app.css").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(CONTENT_TYPE).unwrap(), "text/css; charset=utf-8");
    assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "public, max-age=3600");
    assert!(body.contains("--md-sys-color-primary"));
    assert!(body.contains(TOKEN_DECLARATION));
    assert_eq!(body, APP_CSS);
}

#[test]
fn shared_stylesheet_carries_every_theme_and_accessibility_rule() {
    assert!(APP_CSS.contains("[data-theme=\"light\"]"));
    assert!(APP_CSS.contains("[data-theme=\"black\"]"));
    assert!(APP_CSS.contains("--md-sys-color-surface: #05070a;"));
    assert!(APP_CSS.contains(":focus-visible"));
    assert!(APP_CSS.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(APP_CSS.contains("min-height: 44px;"));
    assert!(APP_CSS.contains("font-size: 1rem;"));
    assert!(!APP_CSS.contains("#38bdf8"));
    assert!(!APP_CSS.contains("#0284c7"));
}

#[tokio::test]
async fn every_page_links_the_shared_stylesheet_without_duplicating_tokens() {
    let app = TestApp::new().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Stylesheet Fixture",
            "Style Author",
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>Chapter</p></body></html>",
        ),
    )
    .await;
    let reader_uri = format!("/reader/{file_id}");

    let authenticated_pages = [
        "/",
        "/settings/devices",
        "/settings/smtp",
        "/settings/import",
        "/settings/plugins",
        "/kindle",
        reader_uri.as_str(),
    ];
    for uri in authenticated_pages {
        let (status, _, html) = fetch(&app.router, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(html.contains(STYLESHEET_LINK), "{uri} does not link the stylesheet");
        assert!(!html.contains(TOKEN_DECLARATION), "{uri} still inlines the token block");
        assert!(!html.contains("#38bdf8"), "{uri} keeps the drifted accent");
        assert!(!html.contains("#0284c7"), "{uri} keeps the drifted accent");
        assert!(!html.contains("<style"), "{uri} still embeds a page stylesheet");
    }

    let (status, _, login_html) = fetch(&app.anonymous_router, "/login").await;
    assert_eq!(status, StatusCode::OK);
    assert!(login_html.contains(STYLESHEET_LINK));
    assert!(!login_html.contains(TOKEN_DECLARATION));
    assert!(!login_html.contains("<style"));
}

#[test]
fn danger_button_is_declared_once() {
    assert_eq!(APP_CSS.matches("\n.btn-danger {").count(), 1);
    assert_eq!(APP_CSS.matches("\n.btn-danger:hover {").count(), 1);
}

#[test]
fn book_grid_uses_the_specified_column_widths() {
    assert!(APP_CSS.contains(DESKTOP_GRID_COLUMNS));
    assert!(APP_CSS.contains(MOBILE_GRID_COLUMNS));
}

#[tokio::test]
async fn theme_init_script_is_public_and_restores_the_saved_theme() {
    let app = TestApp::new().await;
    let (status, headers, body) = fetch(&app.anonymous_router, "/assets/theme-init.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[CONTENT_TYPE].to_str().unwrap().starts_with("text/javascript"));
    assert!(body.contains("foxing-theme"));
    assert!(body.contains("data-theme"));
}

#[test]
fn sort_select_stays_at_sixteen_pixels_to_avoid_ios_focus_zoom() {
    let block_start = APP_CSS.find("\n.sort-select {").expect("sort-select rule");
    let block = &APP_CSS[block_start..block_start + APP_CSS[block_start..].find('}').unwrap()];
    assert!(block.contains("font-size: 1rem;"), "{block}");
}
