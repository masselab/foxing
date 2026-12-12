mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use leptos::prelude::*;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::components::PageShell;
use web::i18n::Language;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8";
const DOCTYPE: &str = "<!DOCTYPE html>";

const SHELL_HEAD_ORDER: [&str; 9] = [
    "<meta charset=\"utf-8\"",
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\"",
    "<title>",
    "<script src=\"/assets/theme-init.js\"></script>",
    "<link rel=\"stylesheet\" href=\"/assets/app.css?v=",
    "<link rel=\"icon\" href=\"/favicon.ico\" sizes=\"32x32\"",
    "<link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"",
    "<link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\"",
    "<script type=\"module\" src=\"/islands/boot.js\"></script>",
];

struct RenderedPage {
    path: String,
    html: String,
}

async fn fetch_page(router: &Router, path: &str, lang: &str) -> RenderedPage {
    let request = Request::builder()
        .uri(path)
        .header(header::ACCEPT, CHROME_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={lang}"))
        .body(Body::empty())
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    RenderedPage {
        path: path.to_string(),
        html: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

fn head_of(page: &RenderedPage) -> &str {
    let start = page
        .html
        .find("<head>")
        .unwrap_or_else(|| panic!("{} has no <head>", page.path));
    let end = page
        .html
        .find("</head>")
        .unwrap_or_else(|| panic!("{} has no </head>", page.path));
    &page.html[start..end + "</head>".len()]
}

fn head_without_title(page: &RenderedPage) -> String {
    let head = head_of(page);
    let title_start = head
        .find("<title>")
        .unwrap_or_else(|| panic!("{} has no <title>", page.path));
    let title_end = head
        .find("</title>")
        .unwrap_or_else(|| panic!("{} has no </title>", page.path));
    format!(
        "{}<title></title>{}",
        &head[..title_start],
        &head[title_end + "</title>".len()..]
    )
}

async fn every_page(app: &TestApp, lang: &str) -> Vec<RenderedPage> {
    let file_id = upload_epub(
        app,
        minimal_epub(
            "Shell Fixture",
            "Page Author",
            "<html><body><p>Text</p></body></html>",
        ),
    )
    .await;
    let signed_in_paths = [
        "/".to_string(),
        "/?q=Shell".to_string(),
        "/settings/devices".to_string(),
        "/settings/smtp".to_string(),
        "/settings/import".to_string(),
        "/settings/plugins".to_string(),
        "/kindle".to_string(),
        "/opds/portal".to_string(),
        "/opds".to_string(),
        format!("/reader/{file_id}"),
    ];
    let mut pages = Vec::new();
    for path in &signed_in_paths {
        pages.push(fetch_page(&app.router, path, lang).await);
    }
    pages.push(fetch_page(&app.anonymous_router, "/login", lang).await);
    pages
}

#[tokio::test]
async fn every_page_renders_one_document_with_the_same_head() {
    for lang in ["en", "fr"] {
        let app = TestApp::new().await;
        let pages = every_page(&app, lang).await;
        let shell = RenderedPage {
            path: "PageShell".to_string(),
            html: view! { <PageShell lang=Language::En title=String::new()>""</PageShell> }
                .to_html(),
        };
        let reference = head_without_title(&shell);
        for page in &pages {
            assert!(
                page.html.starts_with(DOCTYPE),
                "{} does not start with a doctype",
                page.path
            );
            assert_eq!(
                page.html.matches(DOCTYPE).count(),
                1,
                "{} has several doctypes",
                page.path
            );
            assert_eq!(
                page.html.matches("<head>").count(),
                1,
                "{} has several heads",
                page.path
            );
            assert!(
                page.html.contains(&format!("<html lang=\"{lang}\">")),
                "{} is not marked as {lang}",
                page.path
            );
            assert_eq!(
                head_without_title(page),
                reference,
                "{} head differs from the shared shell",
                page.path
            );
        }
    }
}

#[tokio::test]
async fn the_shared_head_loads_its_assets_in_one_order() {
    let app = TestApp::new().await;
    for page in every_page(&app, "en").await {
        let head = head_of(&page);
        let positions = SHELL_HEAD_ORDER
            .iter()
            .map(|element| {
                assert_eq!(
                    head.matches(element).count(),
                    1,
                    "{} head has not exactly one {element}: {head}",
                    page.path
                );
                head.find(element).unwrap()
            })
            .collect::<Vec<_>>();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{} head order differs: {head}",
            page.path
        );
    }
}

#[tokio::test]
async fn every_settings_page_shares_one_header_and_marks_its_tab() {
    let app = TestApp::new().await;
    for path in [
        "/settings/devices",
        "/settings/smtp",
        "/settings/plugins",
        "/settings/import",
    ] {
        let page = fetch_page(&app.router, path, "en").await;
        assert_eq!(
            page.html.matches("<header").count(),
            1,
            "{path}: {}",
            page.html
        );
        assert_eq!(
            page.html.matches("<header class=\"site-header\">").count(),
            1,
            "{path}: {}",
            page.html
        );
        assert_eq!(
            page.html.matches("class=\"tab-item active\"").count(),
            1,
            "{path}"
        );
        assert_eq!(
            page.html.matches("aria-current=\"page\"").count(),
            2,
            "{path}"
        );
        assert!(
            page.html.contains(&format!(
                "href=\"{path}\" aria-current=\"page\" class=\"tab-item active\""
            )),
            "{path} does not mark its own tab: {}",
            page.html
        );
        assert!(
            page.html.contains(&format!(
                "href=\"/set-language?lang=fr&amp;return_to={path}\""
            )),
            "{path} language link does not return to the page: {}",
            page.html
        );
    }
}
