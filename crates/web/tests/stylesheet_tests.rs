mod support;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::assets::APP_CSS;

const FAVICON_LINK: &str = "<link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"";
const STYLESHEET_HREF_PREFIX: &str = "<link rel=\"stylesheet\" href=\"";
const STYLESHEET_LINK: &str = "<link rel=\"stylesheet\" href=\"/assets/app.css?v=";
const TOKEN_DECLARATION: &str = "--md-sys-color-surface-container-highest:";
const DESKTOP_GRID_COLUMNS: &str = "grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));";
const MOBILE_GRID_COLUMNS: &str = "grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));";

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
    assert_eq!(
        headers.get(CONTENT_TYPE).unwrap(),
        "text/css; charset=utf-8"
    );
    assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "no-cache");
    assert!(body.contains("--md-sys-color-primary"));
    assert!(body.contains(TOKEN_DECLARATION));
    assert_eq!(body, APP_CSS);
}

fn linked_stylesheet_href(html: &str) -> &str {
    let start =
        html.find(STYLESHEET_HREF_PREFIX).expect("stylesheet link") + STYLESHEET_HREF_PREFIX.len();
    let length = html[start..].find('"').expect("stylesheet href end");
    &html[start..start + length]
}

#[tokio::test]
async fn pages_link_a_stylesheet_url_that_changes_with_its_content_and_is_cached_for_good() {
    let app = TestApp::new().await;
    let (status, _, login_html) = fetch(&app.anonymous_router, "/login").await;
    assert_eq!(status, StatusCode::OK);
    let href = linked_stylesheet_href(&login_html).to_string();
    let version = href
        .strip_prefix("/assets/app.css?v=")
        .expect("versioned stylesheet href");
    assert_eq!(version.len(), 16, "{href}");
    assert!(version.chars().all(|c| c.is_ascii_hexdigit()), "{href}");

    let (status, _, page_html) = fetch(&app.router, "/settings/devices").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(linked_stylesheet_href(&page_html), href);

    let (status, headers, body) = fetch(&app.anonymous_router, &href).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(CONTENT_TYPE).unwrap(),
        "text/css; charset=utf-8"
    );
    assert_eq!(
        headers.get(CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(body, APP_CSS);

    for stale in ["/assets/app.css", "/assets/app.css?v=0000000000000000"] {
        let (status, headers, body) = fetch(&app.anonymous_router, stale).await;
        assert_eq!(status, StatusCode::OK, "{stale}");
        assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "no-cache", "{stale}");
        assert_eq!(
            headers.get(ETAG).unwrap().to_str().unwrap(),
            format!("\"{version}\""),
            "{stale}"
        );
        assert_eq!(body, APP_CSS, "{stale}");
    }

    let revalidation = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/app.css")
                .header(IF_NONE_MATCH, format!("\"{version}\""))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revalidation.status(), StatusCode::NOT_MODIFIED);
}

#[test]
fn shared_stylesheet_carries_every_theme_and_accessibility_rule() {
    assert!(APP_CSS.contains("[data-theme=\"light\"]"));
    assert!(APP_CSS.contains("[data-theme=\"black\"]"));
    assert!(APP_CSS.contains("--md-sys-color-surface: #060606;"));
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
        "/settings/users",
        "/account",
        "/kindle",
        reader_uri.as_str(),
    ];
    for uri in authenticated_pages {
        let (status, _, html) = fetch(&app.router, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(
            html.contains(STYLESHEET_LINK),
            "{uri} does not link the stylesheet"
        );
        assert!(
            !html.contains(TOKEN_DECLARATION),
            "{uri} still inlines the token block"
        );
        assert!(!html.contains("#38bdf8"), "{uri} keeps the drifted accent");
        assert!(!html.contains("#0284c7"), "{uri} keeps the drifted accent");
        assert!(
            !html.contains("<style"),
            "{uri} still embeds a page stylesheet"
        );
        assert!(
            html.contains(FAVICON_LINK),
            "{uri} does not link the favicon"
        );
    }

    let (status, _, login_html) = fetch(&app.anonymous_router, "/login").await;
    assert_eq!(status, StatusCode::OK);
    assert!(login_html.contains(STYLESHEET_LINK));
    assert!(!login_html.contains(TOKEN_DECLARATION));
    assert!(!login_html.contains("<style"));
    assert!(login_html.contains(FAVICON_LINK));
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
    assert!(headers[CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/javascript"));
    assert!(body.contains("foxing-theme"));
    assert!(body.contains("data-theme"));
}

#[test]
fn sort_select_stays_at_sixteen_pixels_to_avoid_ios_focus_zoom() {
    let block_start = APP_CSS.find("\n.sort-select {").expect("sort-select rule");
    let block = &APP_CSS[block_start..block_start + APP_CSS[block_start..].find('}').unwrap()];
    assert!(block.contains("font-size: 1rem;"), "{block}");
}

const THEME_BLOCK_SELECTORS: [&str; 3] = [
    ":root {",
    "[data-theme=\"light\"] {",
    "[data-theme=\"black\"] {",
];

fn theme_block(selector: &str) -> &'static str {
    let start = APP_CSS
        .match_indices(selector)
        .find(|(index, _)| *index == 0 || APP_CSS.as_bytes()[index - 1] == b'\n')
        .map(|(index, _)| index + selector.len())
        .expect("theme block");
    let end = start + APP_CSS[start..].find('}').expect("theme block end");
    &APP_CSS[start..end]
}

fn stylesheet_without_theme_blocks() -> String {
    let mut remaining = APP_CSS.to_string();
    for selector in THEME_BLOCK_SELECTORS {
        let block = theme_block(selector);
        remaining = remaining.replacen(&format!("{selector}{block}}}"), "", 1);
    }
    remaining
}

fn declaration_values(css: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut segment = String::new();
    for character in css.chars() {
        match character {
            '{' => segment.clear(),
            ';' | '}' => {
                if let Some((_, value)) = segment.split_once(':') {
                    values.push(value.trim().to_string());
                }
                segment.clear();
            }
            other => segment.push(other),
        }
    }
    values
}

fn is_literal_colour(value: &str) -> bool {
    let has_hex = value.match_indices('#').any(|(index, _)| {
        value[index + 1..]
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_hexdigit())
    });
    has_hex
        || ["rgb(", "rgba(", "hsl(", "hsla("]
            .iter()
            .any(|function| value.contains(function))
}

fn token_value(block: &str, token: &str) -> Option<String> {
    let declaration = format!("{token}:");
    block
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(declaration.as_str()))
        .map(|value| value.trim().trim_end_matches(';').trim().to_string())
}

fn themed_token(theme: &str, token: &str) -> String {
    let own = token_value(theme_block(theme), token);
    own.or_else(|| token_value(theme_block(":root {"), token))
        .unwrap_or_else(|| panic!("{token} is not declared for {theme}"))
}

fn relative_luminance(hex: &str) -> f64 {
    let digits = hex.trim_start_matches('#');
    assert_eq!(digits.len(), 6, "{hex} is not a six digit colour");
    let channel = |range: std::ops::Range<usize>| {
        let value = f64::from(u8::from_str_radix(&digits[range], 16).unwrap()) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(0..2) + 0.7152 * channel(2..4) + 0.0722 * channel(4..6)
}

fn contrast_ratio(first: &str, second: &str) -> f64 {
    let (a, b) = (relative_luminance(first), relative_luminance(second));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn colours_are_only_declared_inside_theme_blocks() {
    let literals: Vec<String> = declaration_values(&stylesheet_without_theme_blocks())
        .into_iter()
        .filter(|value| !value.starts_with("--"))
        .filter(|value| is_literal_colour(value))
        .collect();
    assert!(
        literals.is_empty(),
        "hard-coded colours outside theme blocks: {literals:?}"
    );
}

#[test]
fn outline_token_is_reserved_for_borders() {
    let text_rules: Vec<&str> = APP_CSS
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("color: var(--md-sys-color-outline)"))
        .collect();
    assert!(text_rules.is_empty(), "{text_rules:?}");
}

#[test]
fn text_tokens_reach_wcag_aa_on_every_theme_surface() {
    let text_tokens = [
        "--text-muted",
        "--success",
        "--danger",
        "--md-sys-color-error",
        "--badge-kindle-text",
        "--badge-kobo-text",
    ];
    let surfaces = [
        "--md-sys-color-surface",
        "--md-sys-color-surface-container-low",
        "--md-sys-color-surface-container",
        "--md-sys-color-surface-container-high",
    ];
    for theme in THEME_BLOCK_SELECTORS {
        for text in text_tokens {
            let foreground = themed_token(theme, text);
            for surface in surfaces {
                let background = themed_token(theme, surface);
                let ratio = contrast_ratio(&foreground, &background);
                assert!(
                    ratio >= 4.5,
                    "{theme} {text} {foreground} on {surface} {background} is {ratio:.2}:1"
                );
            }
        }
    }
}

#[test]
fn danger_button_text_reaches_wcag_aa() {
    for background in ["--danger-solid", "--danger-solid-hover"] {
        let ratio = contrast_ratio(
            &themed_token(":root {", "--on-danger-solid"),
            &themed_token(":root {", background),
        );
        assert!(ratio >= 4.5, "{background} is {ratio:.2}:1");
    }
}

const MARKUP_SOURCES: [(&str, &str); 24] = [
    (
        "web/account_page.rs",
        include_str!("../src/components/account_page.rs"),
    ),
    (
        "islands/auth_menu.rs",
        include_str!("../../islands/src/auth_menu.rs"),
    ),
    (
        "islands/book_card.rs",
        include_str!("../../islands/src/book_card.rs"),
    ),
    (
        "islands/confirm_button.rs",
        include_str!("../../islands/src/confirm_button.rs"),
    ),
    (
        "islands/device_picker.rs",
        include_str!("../../islands/src/device_picker.rs"),
    ),
    (
        "islands/epub_reader.rs",
        include_str!("../../islands/src/epub_reader.rs"),
    ),
    ("islands/opds.rs", include_str!("../../islands/src/opds.rs")),
    (
        "islands/search_bar.rs",
        include_str!("../../islands/src/search_bar.rs"),
    ),
    (
        "islands/smtp_test.rs",
        include_str!("../../islands/src/smtp_test.rs"),
    ),
    (
        "islands/sort_select.rs",
        include_str!("../../islands/src/sort_select.rs"),
    ),
    (
        "islands/theme_toggle.rs",
        include_str!("../../islands/src/theme_toggle.rs"),
    ),
    (
        "islands/upload.rs",
        include_str!("../../islands/src/upload.rs"),
    ),
    (
        "web/book_card.rs",
        include_str!("../src/components/book_card.rs"),
    ),
    (
        "web/book_grid.rs",
        include_str!("../src/components/book_grid.rs"),
    ),
    (
        "web/catalog_nav.rs",
        include_str!("../src/components/catalog_nav.rs"),
    ),
    (
        "web/devices_page.rs",
        include_str!("../src/components/devices_page.rs"),
    ),
    (
        "web/import_page.rs",
        include_str!("../src/components/import_page.rs"),
    ),
    ("web/layout.rs", include_str!("../src/components/layout.rs")),
    (
        "web/login_page.rs",
        include_str!("../src/components/login_page.rs"),
    ),
    (
        "web/opds_portal.rs",
        include_str!("../src/components/opds_portal.rs"),
    ),
    ("web/reader.rs", include_str!("../src/components/reader.rs")),
    (
        "web/settings.rs",
        include_str!("../src/components/settings.rs"),
    ),
    (
        "web/smtp_page.rs",
        include_str!("../src/components/smtp_page.rs"),
    ),
    (
        "web/users_page.rs",
        include_str!("../src/components/users_page.rs"),
    ),
];

#[test]
fn markup_carries_no_inline_styles_or_colour_literals() {
    for (name, source) in MARKUP_SOURCES {
        assert!(
            !source.contains("style="),
            "{name} has an inline style attribute"
        );
        assert!(!source.contains("<style"), "{name} embeds a stylesheet");
        assert!(
            !source.contains("style:"),
            "{name} renders an inline style the content security policy blocks"
        );
        assert!(
            !source.contains("rgb(") && !source.contains("rgba("),
            "{name} hard-codes a colour"
        );
        let hex_literal = source.match_indices("\"#").any(|(index, _)| {
            let digits: String = source[index + 2..]
                .chars()
                .take_while(char::is_ascii_hexdigit)
                .collect();
            matches!(digits.len(), 3 | 6 | 8) && source[index + 2 + digits.len()..].starts_with('"')
        });
        assert!(!hex_literal, "{name} hard-codes a hex colour");
    }
}

#[tokio::test]
async fn favicon_is_a_public_svg() {
    let app = TestApp::new().await;
    let (status, headers, body) = fetch(&app.anonymous_router, "/favicon.svg").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(CONTENT_TYPE).unwrap(), "image/svg+xml");
    assert!(body.starts_with("<svg"));
}

#[tokio::test]
async fn bitmap_icons_are_public() {
    let app = TestApp::new().await;
    for (uri, content_type, magic) in [
        ("/favicon.ico", "image/x-icon", &[0, 0, 1, 0][..]),
        (
            "/apple-touch-icon.png",
            "image/png",
            &[0x89, b'P', b'N', b'G'][..],
        ),
    ] {
        let response = app
            .anonymous_router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert_eq!(response.headers().get(CONTENT_TYPE).unwrap(), content_type);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert!(bytes.starts_with(magic), "{uri} is not a {content_type}");
    }
}

#[test]
fn every_declaration_ends_with_a_semicolon() {
    let unterminated: Vec<(usize, &str)> = APP_CSS
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && line.contains(':'))
        .filter(|(_, line)| {
            !line.ends_with(';')
                && !line.ends_with('{')
                && !line.ends_with('}')
                && !line.ends_with(',')
        })
        .collect();
    assert!(
        unterminated.is_empty(),
        "declarations without a semicolon: {unterminated:?}"
    );
}
