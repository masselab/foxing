mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

struct Answer {
    status: StatusCode,
    location: Option<String>,
    content_type: String,
    body: String,
}

async fn send(app: &TestApp, request: Request<Body>) -> Answer {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let header_text = |name| {
        response
            .headers()
            .get(name)
            .map(|value: &axum::http::HeaderValue| value.to_str().unwrap().to_string())
    };
    let location = header_text(header::LOCATION);
    let content_type = header_text(header::CONTENT_TYPE).unwrap_or_default();
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    Answer {
        status,
        location,
        content_type,
        body,
    }
}

fn browser_upload(file_name: &str, bytes: &[u8]) -> Request<Body> {
    let boundary = "browser-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .body(Body::from(body))
        .unwrap()
}

fn browser_form(uri: &str, body: &str, language: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn catalog_after(app: &TestApp, location: &str, language: &str) -> String {
    let request = Request::builder()
        .uri(location)
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::empty())
        .unwrap();
    send(app, request).await.body
}

#[tokio::test]
async fn failed_browser_uploads_redirect_back_with_a_translated_message() {
    let app = TestApp::new().await;
    let epub = minimal_epub("Twice", "Author", "<html><body><p>x</p></body></html>");
    upload_epub(&app, epub.clone()).await;

    for (file_name, bytes, code, english, french) in [
        (
            "twice.epub",
            epub.clone(),
            "duplicate",
            "This file is already in the library",
            "Ce fichier est déjà dans la bibliothèque",
        ),
        (
            "broken.epub",
            b"not a zip archive".to_vec(),
            "unreadable",
            "This file could not be read",
            "Ce fichier n'a pas pu être lu",
        ),
        (
            "notes.txt",
            b"plain text".to_vec(),
            "unsupported",
            "Unsupported format",
            "Format non pris en charge",
        ),
    ] {
        let answer = send(&app, browser_upload(file_name, &bytes)).await;
        assert_eq!(
            answer.status,
            StatusCode::SEE_OTHER,
            "{file_name}: {}",
            answer.body
        );
        let location = answer.location.unwrap();
        assert_eq!(location, format!("/?upload_error={code}"));
        let english_page = catalog_after(&app, &location, "en").await;
        assert!(english_page.contains("role=\"alert\""), "{file_name}");
        assert!(english_page.contains(english), "{file_name}");
        let french_page = catalog_after(&app, &location, "fr").await;
        assert!(
            french_page.contains(french) || french_page.contains(&html_escaped(french)),
            "{file_name}"
        );
    }

    let api = Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=x")
        .header(header::ACCEPT, "application/json")
        .body(Body::from("--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.epub\"\r\n\r\nbad\r\n--x--\r\n"))
        .unwrap();
    let answer = send(&app, api).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(answer.content_type.starts_with("application/json"));
}

fn html_escaped(text: &str) -> String {
    text.replace('\'', "&#x27;")
}

#[tokio::test]
async fn failed_device_form_rerenders_the_page_with_the_error_and_the_input() {
    let app = TestApp::new().await;
    let answer = send(
        &app,
        browser_form(
            "/settings/devices",
            "name=My+Reader&email=bad&kind=kobo",
            "en",
        ),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.content_type.starts_with("text/html"));
    assert!(answer.body.contains("role=\"alert\""));
    assert!(
        answer
            .body
            .contains("Could not save: the email address is not valid."),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("value=\"My Reader\""));
    assert!(answer.body.contains("<option value=\"kobo\" selected"));

    let answer = send(
        &app,
        browser_form("/settings/devices", "email=a%40b.co", "fr"),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(
        answer.body.contains("un champ obligatoire est manquant"),
        "{}",
        answer.body
    );
    assert!(app
        .state
        .list_devices_use_case
        .execute()
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn failed_smtp_form_rerenders_the_settings_page_with_the_error() {
    let app = TestApp::new().await;
    let base = "host=smtp.example.com&username=u&password=p&encryption=STARTTLS&sender_name=F";

    let answer = send(
        &app,
        browser_form(
            "/settings/smtp",
            &format!("{base}&port=99999&sender_email=s%40example.com"),
            "en",
        ),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.content_type.starts_with("text/html"));
    assert!(
        answer
            .body
            .contains("the SMTP port must be a number between 1 and 65535"),
        "{}",
        answer.body
    );

    let answer = send(
        &app,
        browser_form(
            "/settings/smtp",
            &format!("{base}&port=587&sender_email=nope"),
            "fr",
        ),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(
        answer.body.contains(
            "Enregistrement impossible : l'adresse e-mail d'expédition n'est pas valide."
        ),
        "{}",
        answer.body
    );
    assert!(app
        .state
        .get_smtp_config_use_case
        .execute()
        .await
        .unwrap()
        .is_none());

    let answer = send(
        &app,
        browser_form(
            "/settings/smtp",
            &format!("{base}&port=587&sender_email=s%40example.com"),
            "en",
        ),
    )
    .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.location.as_deref(), Some("/settings/smtp?saved=1"));
}

#[tokio::test]
async fn malformed_login_form_rerenders_the_login_page() {
    let app = TestApp::new().await;
    for body in ["username=someone", "", "password=only"] {
        let request = Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ACCEPT, BROWSER_ACCEPT)
            .header(header::COOKIE, "foxing_lang=en")
            .body(Body::from(body))
            .unwrap();
        let answer = app.anonymous_router.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{body}");
        let content_type = answer
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            content_type.starts_with("text/html"),
            "{body}: {content_type}"
        );
        let page = String::from_utf8(
            answer
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(page.contains("action=\"/login\""), "{body}");
        assert!(
            page.contains("Enter both the username and the password."),
            "{body}"
        );
    }
}

#[tokio::test]
async fn malformed_import_path_form_rerenders_the_import_page() {
    let app = TestApp::new().await;
    let answer = send(
        &app,
        browser_form("/api/import/calibre/path", "wrong_field=x", "en"),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.content_type.starts_with("text/html"));
    assert!(
        answer
            .body
            .contains("a required field is missing or invalid"),
        "{}",
        answer.body
    );
}

fn browser_get(app_router: &axum::Router, uri: &str) -> impl std::future::Future<Output = Answer> {
    let request = Request::builder()
        .uri(uri)
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, "foxing_lang=en")
        .body(Body::empty())
        .unwrap();
    let router = app_router.clone();
    async move {
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .map(|value| value.to_str().unwrap().to_string());
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|value| value.to_str().unwrap().to_string())
            .unwrap_or_default();
        let body = String::from_utf8(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        Answer {
            status,
            location,
            content_type,
            body,
        }
    }
}

#[tokio::test]
async fn refused_device_form_stays_on_the_devices_settings_address() {
    let app = TestApp::builder().file_database().build().await;
    app.state
        .create_device_use_case
        .execute(
            "Kitchen Kindle",
            "taken@kindle.com",
            domain::DeviceKind::Kindle,
        )
        .await
        .unwrap();

    let page = browser_get(&app.router, "/settings/devices").await;
    assert!(
        page.body
            .contains("<form action=\"/settings/devices\" method=\"post\""),
        "{}",
        page.body
    );

    let answer = send(
        &app,
        browser_form(
            "/settings/devices",
            "name=Bedroom+Kobo&email=taken%40kindle.com&kind=kobo",
            "en",
        ),
    )
    .await;
    assert_eq!(answer.status, StatusCode::CONFLICT, "{}", answer.body);
    assert!(answer.content_type.starts_with("text/html"));
    assert!(answer.body.contains("role=\"alert\""));
    assert!(
        answer.body.contains("value=\"Bedroom Kobo\""),
        "{}",
        answer.body
    );
    assert!(
        answer.body.contains("value=\"taken@kindle.com\""),
        "{}",
        answer.body
    );
    assert!(answer.body.contains("<option value=\"kobo\" selected"));
    assert!(answer
        .body
        .contains("<form action=\"/settings/devices\" method=\"post\""));

    let saved = send(
        &app,
        browser_form(
            "/settings/devices",
            "name=Bedroom+Kobo&email=free%40kobo.com&kind=kobo",
            "en",
        ),
    )
    .await;
    assert_eq!(saved.status, StatusCode::SEE_OTHER);
    assert_eq!(saved.location.as_deref(), Some("/settings/devices"));
    assert_eq!(
        app.state
            .list_devices_use_case
            .execute()
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn reloading_the_device_form_endpoint_never_answers_a_blank_page() {
    let app = TestApp::builder().file_database().build().await;

    let signed_in = browser_get(&app.router, "/api/devices/form").await;
    assert_eq!(
        signed_in.status,
        StatusCode::SEE_OTHER,
        "{}",
        signed_in.body
    );
    assert_eq!(signed_in.location.as_deref(), Some("/settings/devices"));

    let anonymous = browser_get(&app.anonymous_router, "/api/devices/form").await;
    assert_eq!(
        anonymous.status,
        StatusCode::SEE_OTHER,
        "{}",
        anonymous.body
    );
    assert_eq!(
        anonymous.location.as_deref(),
        Some("/login?next=/api/devices/form")
    );
}
