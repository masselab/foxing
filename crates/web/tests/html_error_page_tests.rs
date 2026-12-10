mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use domain::UserRole;
use http_body_util::BodyExt;
use support::reader_fixtures::replace_stored_book;
use support::{minimal_epub, session_cookie, upload_epub, TestApp};
use tower::ServiceExt;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7";
const FIREFOX_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const SAFARI_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const JSON_ACCEPT: &str = "application/json";

struct Answer {
    uri: String,
    status: StatusCode,
    content_type: String,
    body: String,
}

async fn fetch(router: &Router, uri: &str, accept: Option<&str>, cookies: &[String]) -> Answer {
    let mut request = Request::builder().uri(uri);
    if let Some(accept) = accept {
        request = request.header(header::ACCEPT, accept);
    }
    if !cookies.is_empty() {
        request = request.header(header::COOKIE, cookies.join("; "));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_string())
        .unwrap_or_default();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        uri: uri.to_string(),
        status,
        content_type,
        body: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

fn language_cookie(lang: &str) -> String {
    format!("foxing_lang={lang}")
}

fn heading_for(status: StatusCode, lang: &str) -> &'static str {
    match (status.as_u16(), lang) {
        (400, "en") => "This address is not valid",
        (400, _) => "Adresse non valide",
        (403, "en") => "Access denied",
        (403, _) => "Accès refusé",
        (404, "en") => "Page not found",
        (404, _) => "Page introuvable",
        (422, "en") => "This book cannot be opened",
        (422, _) => "Ce livre ne peut pas être ouvert",
        (other, _) => panic!("no expected heading for {other}"),
    }
}

fn assert_error_page(answer: &Answer, status: StatusCode, lang: &str) {
    let uri = &answer.uri;
    assert_eq!(answer.status, status, "{uri} ({lang}): {}", answer.body);
    assert!(
        answer.content_type.starts_with("text/html"),
        "{uri} ({lang}) answered {}: {}",
        answer.content_type,
        answer.body
    );
    let html = &answer.body;
    assert!(
        html.starts_with("<!DOCTYPE html>"),
        "{uri} ({lang}) is not a full page: {html}"
    );
    assert!(
        html.contains(&format!("<html lang=\"{lang}\"")),
        "{uri} ({lang}) has the wrong page language"
    );
    assert!(
        html.contains("<link rel=\"stylesheet\" href=\"/assets/app.css?v="),
        "{uri} ({lang}) is not in the page shell"
    );
    assert!(
        html.contains("<main"),
        "{uri} ({lang}) has no main landmark"
    );
    let heading = heading_for(status, lang);
    assert!(html.contains("<h1"), "{uri} ({lang}) has no heading");
    assert!(
        html.contains(heading),
        "{uri} ({lang}) does not say \"{heading}\": {html}"
    );
    assert!(
        html.contains(&status.as_u16().to_string()),
        "{uri} ({lang}) does not show the status"
    );
    assert!(
        html.contains("href=\"/\""),
        "{uri} ({lang}) has no way back to the library"
    );
    assert!(
        html.contains("href=\"/set-language?lang="),
        "{uri} ({lang}) has no language switch"
    );
    assert!(
        !html.contains("{\"error\""),
        "{uri} ({lang}) leaked the JSON error: {html}"
    );
}

fn assert_json_error(answer: &Answer, status: StatusCode) {
    let uri = &answer.uri;
    assert_eq!(answer.status, status, "{uri}: {}", answer.body);
    assert!(
        answer.content_type.starts_with("application/json"),
        "{uri} answered {}: {}",
        answer.content_type,
        answer.body
    );
    let json: serde_json::Value = serde_json::from_str(&answer.body)
        .unwrap_or_else(|error| panic!("{uri} body is not JSON ({error}): {}", answer.body));
    assert!(
        json["error"].is_string(),
        "{uri} has no error field: {json}"
    );
}

async fn member_cookie(app: &TestApp) -> String {
    app.state
        .create_user_use_case
        .execute("plain_member", "member-password", UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .login_use_case
        .execute("plain_member", "member-password")
        .await
        .unwrap();
    session_cookie(issued.token.as_str())
}

#[tokio::test]
async fn catalog_pager_input_errors_render_a_translated_html_page() {
    let app = TestApp::builder().file_database().build().await;
    assert_working_pages_answer_200(&app).await;
    for accept in [CHROME_ACCEPT, FIREFOX_ACCEPT, SAFARI_ACCEPT] {
        for lang in ["en", "fr"] {
            for uri in [
                "/?page=abc",
                "/?per_page=500",
                "/?page=0",
                "/?sort=sideways",
            ] {
                let answer = fetch(&app.router, uri, Some(accept), &[language_cookie(lang)]).await;
                assert_error_page(&answer, StatusCode::BAD_REQUEST, lang);
            }
        }
    }
}

#[tokio::test]
async fn reader_page_errors_render_a_translated_html_page() {
    let app = TestApp::builder().file_database().build().await;
    let broken = upload_epub(
        &app,
        minimal_epub("Broken Later", "Fixture Author", "<p>one</p>"),
    )
    .await;
    replace_stored_book(&app, broken, b"this is not a zip archive").await;
    let unknown = uuid::Uuid::new_v4();
    for lang in ["en", "fr"] {
        let cookies = [language_cookie(lang)];
        let cases = [
            ("/reader/not-a-book".to_string(), StatusCode::BAD_REQUEST),
            (format!("/reader/{unknown}"), StatusCode::NOT_FOUND),
            (
                format!("/reader/{broken}"),
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
        ];
        for (uri, status) in cases {
            let answer = fetch(&app.router, &uri, Some(CHROME_ACCEPT), &cookies).await;
            assert_error_page(&answer, status, lang);
        }
    }
}

#[tokio::test]
async fn kindle_and_portal_errors_render_a_translated_html_page() {
    let app = TestApp::builder().file_database().build().await;
    for lang in ["en", "fr"] {
        for uri in [
            "/kindle?page=abc",
            "/opds/portal?page=abc",
            "/kindle?page=0",
        ] {
            let answer = fetch(
                &app.router,
                uri,
                Some(CHROME_ACCEPT),
                &[language_cookie(lang)],
            )
            .await;
            assert_error_page(&answer, StatusCode::BAD_REQUEST, lang);
        }
    }
}

#[tokio::test]
async fn settings_pages_answer_a_member_with_an_html_forbidden_page() {
    let app = TestApp::builder().file_database().build().await;
    let member = member_cookie(&app).await;
    for lang in ["en", "fr"] {
        let cookies = [member.clone(), language_cookie(lang)];
        for uri in [
            "/settings",
            "/settings/devices",
            "/settings/smtp",
            "/settings/plugins",
            "/settings/import",
        ] {
            let answer = fetch(&app.anonymous_router, uri, Some(CHROME_ACCEPT), &cookies).await;
            assert_error_page(&answer, StatusCode::FORBIDDEN, lang);
        }
    }
    let api = fetch(
        &app.anonymous_router,
        "/settings",
        Some(JSON_ACCEPT),
        &[member],
    )
    .await;
    assert_json_error(&api, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn unknown_routes_answer_browsers_with_html_and_api_clients_with_json() {
    let app = TestApp::builder().file_database().build().await;
    for lang in ["en", "fr"] {
        let cookies = [language_cookie(lang)];
        for router in [&app.router, &app.anonymous_router] {
            for uri in ["/does-not-exist", "/settings/nothing-here", "/reader/a/b"] {
                let answer = fetch(router, uri, Some(CHROME_ACCEPT), &cookies).await;
                assert_error_page(&answer, StatusCode::NOT_FOUND, lang);
            }
        }
    }
    for (uri, accept) in [
        ("/does-not-exist", Some(JSON_ACCEPT)),
        ("/does-not-exist", None),
        ("/api/does-not-exist", Some(CHROME_ACCEPT)),
        ("/api/books/x/nothing", Some(CHROME_ACCEPT)),
    ] {
        let answer = fetch(&app.router, uri, accept, &[]).await;
        assert_json_error(&answer, StatusCode::NOT_FOUND);
    }
    assert_api_clients_keep_json(&app).await;
}

async fn assert_api_clients_keep_json(app: &TestApp) {
    let unknown = uuid::Uuid::new_v4();
    let cases = [
        (
            "/api/books?page=abc".to_string(),
            Some(CHROME_ACCEPT),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/books?per_page=500".to_string(),
            Some(CHROME_ACCEPT),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/books/not-a-book/download".to_string(),
            Some(CHROME_ACCEPT),
            StatusCode::BAD_REQUEST,
        ),
        (
            format!("/api/books/{unknown}/download"),
            Some(CHROME_ACCEPT),
            StatusCode::NOT_FOUND,
        ),
        (
            "/?page=abc".to_string(),
            Some(JSON_ACCEPT),
            StatusCode::BAD_REQUEST,
        ),
        ("/?page=abc".to_string(), None, StatusCode::BAD_REQUEST),
        (
            "/reader/not-a-book".to_string(),
            Some(JSON_ACCEPT),
            StatusCode::BAD_REQUEST,
        ),
        (format!("/reader/{unknown}"), None, StatusCode::NOT_FOUND),
    ];
    for (uri, accept, status) in cases {
        let answer = fetch(&app.router, &uri, accept, &[]).await;
        assert_json_error(&answer, status);
    }
    let fragment = fetch(
        &app.router,
        "/fragments/books?page=abc",
        Some("text/html"),
        &[],
    )
    .await;
    assert_json_error(&fragment, StatusCode::BAD_REQUEST);
}

async fn assert_working_pages_answer_200(app: &TestApp) {
    let file_id = upload_epub(
        app,
        minimal_epub("Readable", "Fixture Author", "<p>one</p>"),
    )
    .await;
    for uri in [
        "/".to_string(),
        "/?page=1&per_page=24".to_string(),
        format!("/reader/{file_id}"),
        "/kindle".to_string(),
        "/settings/smtp".to_string(),
    ] {
        let answer = fetch(
            &app.router,
            &uri,
            Some(CHROME_ACCEPT),
            &[language_cookie("en")],
        )
        .await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}");
        assert!(answer.content_type.starts_with("text/html"), "{uri}");
    }
}
