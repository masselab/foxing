mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const ENGLISH_DETAIL: [&str; 9] = [
    "Detail",
    "Invalid email address",
    "is longer than",
    "cannot be",
    "cannot contain",
    "exceeds",
    "Path does not exist",
    "IMPORT_ROOT to allow",
    "metadata.db database",
];
const FRENCH_MARKERS: [&str; 4] = ["Détail", "impossible", "caractères", "adresse e-mail"];

struct Answer {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

async fn send(app: &TestApp, request: Request<Body>) -> Answer {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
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
        body,
    }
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

fn browser_multipart(uri: &str, file_name: &str, bytes: &[u8], language: &str) -> Request<Body> {
    let boundary = "alert-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::from(body))
        .unwrap()
}

fn page_in(uri: &str, language: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::empty())
        .unwrap()
}

fn alert_text(page: &str) -> String {
    let start = page
        .find("class=\"alert alert-error\"")
        .unwrap_or_else(|| panic!("no alert in the page: {page:.3000}"));
    let rest = &page[start..];
    let end = rest.find("</div>").unwrap_or(rest.len());
    rest[..end].replace("&#x27;", "'").replace("&quot;", "\"")
}

fn assert_fully_english(alert: &str, expected: &str) {
    assert!(alert.contains(expected), "missing {expected:?} in {alert}");
    for french in FRENCH_MARKERS {
        assert!(
            !alert.contains(french),
            "French {french:?} in the English alert: {alert}"
        );
    }
}

fn assert_fully_french(alert: &str, expected: &str) {
    assert!(alert.contains(expected), "missing {expected:?} in {alert}");
    for english in ENGLISH_DETAIL {
        assert!(
            !alert.contains(english),
            "English {english:?} in the French alert: {alert}"
        );
    }
}

#[tokio::test]
async fn the_device_form_explains_an_invalid_email_in_the_user_language() {
    let app = TestApp::new().await;
    let form = "name=Desk+Kindle&email=not-an-address&kind=kindle";

    let english = send(&app, browser_form("/api/devices/form", form, "en")).await;
    assert_eq!(english.status, StatusCode::BAD_REQUEST);
    assert_fully_english(
        &alert_text(&english.body),
        "Could not save: the email address is not valid.",
    );

    let french = send(&app, browser_form("/api/devices/form", form, "fr")).await;
    assert_eq!(french.status, StatusCode::BAD_REQUEST);
    assert_fully_french(
        &alert_text(&french.body),
        "Enregistrement impossible : l'adresse e-mail n'est pas valide.",
    );
}

#[tokio::test]
async fn the_device_form_names_the_device_name_limit_in_the_user_language() {
    let app = TestApp::new().await;
    let form = format!(
        "name={}&email=reader%40kindle.com&kind=kindle",
        "N".repeat(101)
    );

    let english = send(&app, browser_form("/api/devices/form", &form, "en")).await;
    assert_eq!(english.status, StatusCode::BAD_REQUEST);
    assert_fully_english(
        &alert_text(&english.body),
        "the e-reader name is longer than 100 characters.",
    );

    let french = send(&app, browser_form("/api/devices/form", &form, "fr")).await;
    assert_eq!(french.status, StatusCode::BAD_REQUEST);
    assert_fully_french(
        &alert_text(&french.body),
        "le nom de la liseuse dépasse 100 caractères.",
    );
}

#[tokio::test]
async fn the_smtp_form_explains_a_blank_host_in_the_user_language() {
    let app = TestApp::new().await;
    let form = "host=+&port=587&username=me&password=secret&encryption=StartTls&sender_email=me%40example.com&sender_name=Foxing";

    let english = send(&app, browser_form("/settings/smtp", form, "en")).await;
    assert_eq!(english.status, StatusCode::BAD_REQUEST);
    assert_fully_english(
        &alert_text(&english.body),
        "Could not save: the SMTP server field is required.",
    );

    let french = send(&app, browser_form("/settings/smtp", form, "fr")).await;
    assert_eq!(french.status, StatusCode::BAD_REQUEST);
    assert_fully_french(
        &alert_text(&french.body),
        "Enregistrement impossible : le champ serveur SMTP est obligatoire.",
    );
}

#[tokio::test]
async fn the_import_page_explains_a_disabled_path_import_in_the_user_language() {
    let app = TestApp::new().await;
    let form = "path=%2Fsrv%2Fcalibre";

    let english = send(&app, browser_form("/api/import/calibre/path", form, "en")).await;
    assert_eq!(english.status, StatusCode::FORBIDDEN);
    assert_fully_english(
        &alert_text(&english.body),
        "Import failed: importing from a server folder is turned off on this server.",
    );

    let french = send(&app, browser_form("/api/import/calibre/path", form, "fr")).await;
    assert_eq!(french.status, StatusCode::FORBIDDEN);
    assert_fully_french(
        &alert_text(&french.body),
        "Import impossible : l'import depuis un dossier du serveur est désactivé sur ce serveur.",
    );
}

#[tokio::test]
async fn the_import_page_explains_an_unreadable_calibre_file_in_the_user_language() {
    let app = TestApp::new().await;
    let not_a_database = b"plain text, not a Calibre database";

    let english = send(
        &app,
        browser_multipart(
            "/api/import/calibre/upload",
            "metadata.db",
            not_a_database,
            "en",
        ),
    )
    .await;
    assert_eq!(english.status, StatusCode::BAD_REQUEST);
    assert_fully_english(
        &alert_text(&english.body),
        "Import failed: this file is not a readable Calibre library",
    );

    let french = send(
        &app,
        browser_multipart(
            "/api/import/calibre/upload",
            "metadata.db",
            not_a_database,
            "fr",
        ),
    )
    .await;
    assert_eq!(french.status, StatusCode::BAD_REQUEST);
    assert_fully_french(
        &alert_text(&french.body),
        "Import impossible : ce fichier n'est pas une bibliothèque Calibre lisible",
    );
}

#[tokio::test]
async fn an_upload_with_an_overlong_title_is_reported_as_unusable_metadata_not_as_damaged() {
    let app = TestApp::new().await;
    let epub = minimal_epub(&"T".repeat(513), "Author", "<p>chapter</p>");

    for (language, expected, damaged) in [
        ("en", "its title, author or summary is too long or holds control characters", "damaged"),
        ("fr", "son titre, son auteur ou son résumé est trop long ou contient des caractères de contrôle", "corrompu"),
    ] {
        let uploaded = send(&app, browser_multipart("/api/books/upload", "long.epub", &epub, language)).await;
        assert_eq!(uploaded.status, StatusCode::SEE_OTHER);
        let location = uploaded.location.expect("a redirect to the catalog");
        assert_eq!(location, "/?upload_error=unusable_metadata");
        let catalog = send(&app, page_in(&location, language)).await;
        let alert = alert_text(&catalog.body);
        assert!(alert.contains(expected), "{language}: {alert}");
        assert!(alert.contains("512") && alert.contains("1024"), "{language}: {alert}");
        assert!(!alert.contains(damaged), "{language}: {alert}");
    }
}

#[tokio::test]
async fn the_upload_api_tags_unusable_metadata_with_its_own_code() {
    let app = TestApp::new().await;
    let epub = minimal_epub("Title", &"A".repeat(1025), "<p>chapter</p>");
    let boundary = "api-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"long.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").as_bytes());
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let request = Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, "application/json")
        .body(Body::from(body))
        .unwrap();
    let answer = send(&app, request).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let json: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    assert_eq!(json["code"], "unusable_metadata", "{json}");
    assert!(
        json["error"]
            .as_str()
            .unwrap()
            .contains("Author byline is longer than 1024 characters"),
        "{json}"
    );
}

async fn patch_metadata(
    app: &TestApp,
    book_id: &str,
    payload: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let request = Request::builder()
        .method("PATCH")
        .uri(format!("/api/books/{book_id}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap();
    let answer = send(app, request).await;
    (answer.status, serde_json::from_str(&answer.body).unwrap())
}

#[tokio::test]
async fn metadata_edits_tag_each_validation_problem_with_a_field_and_a_reason() {
    let app = TestApp::new().await;
    upload_epub(
        &app,
        minimal_epub("Short Title", "Some Author", "<p>chapter</p>"),
    )
    .await;
    let listed = send(
        &app,
        Request::builder()
            .uri("/api/books")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let books: serde_json::Value = serde_json::from_str(&listed.body).unwrap();
    let book_id = books[0]["id"].as_str().unwrap().to_string();

    let cases = [
        (
            serde_json::json!({ "title": "T".repeat(513), "author_name": "Some Author" }),
            serde_json::json!({ "field": "book_title", "problem": "too_long", "limit": 512 }),
            "Book title is longer than 512 characters",
        ),
        (
            serde_json::json!({ "title": "Short Title", "author_name": "A".repeat(1025) }),
            serde_json::json!({ "field": "author", "problem": "too_long", "limit": 1024 }),
            "Author byline is longer than 1024 characters",
        ),
        (
            serde_json::json!({ "title": "Bell\u{7}Title", "author_name": "Some Author" }),
            serde_json::json!({ "field": "book_title", "problem": "control_characters" }),
            "Book title cannot contain control characters",
        ),
    ];
    for (payload, expected, english) in cases {
        let (status, json) = patch_metadata(&app, &book_id, payload).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{json}");
        assert_eq!(json["code"], "invalid_input", "{json}");
        assert_eq!(json["invalid_input"], expected, "{json}");
        assert!(json["error"].as_str().unwrap().contains(english), "{json}");
    }
}
