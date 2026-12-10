mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{TestApp, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

async fn submit(router: &Router, uri: &str, body: &str, language: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let page = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    (status, page)
}

fn tag_with_id<'a>(page: &'a str, id: &str) -> &'a str {
    let marker = format!("id=\"{id}\"");
    let at = page
        .find(&marker)
        .unwrap_or_else(|| panic!("no element with {marker}"));
    let start = page[..at].rfind('<').unwrap();
    let end = at + page[at..].find('>').unwrap();
    &page[start..=end]
}

fn assert_refused(page: &str, field: &str, message_id: &str, focused: bool) {
    let tag = tag_with_id(page, field);
    assert!(
        tag.contains("aria-invalid=\"true\""),
        "{field} not marked invalid: {tag}"
    );
    assert!(
        tag.contains(&format!("aria-describedby=\"{message_id}\"")),
        "{field} not linked to the message: {tag}"
    );
    assert_eq!(
        tag.contains(" autofocus"),
        focused,
        "{field} autofocus: {tag}"
    );
    let message = tag_with_id(page, message_id);
    assert!(message.contains("role=\"alert\""), "{message}");
}

fn assert_accepted(page: &str, field: &str) {
    let tag = tag_with_id(page, field);
    assert!(
        !tag.contains("aria-invalid"),
        "{field} wrongly marked: {tag}"
    );
    assert!(
        !tag.contains("aria-describedby"),
        "{field} wrongly linked: {tag}"
    );
    assert!(
        !tag.contains(" autofocus"),
        "{field} wrongly focused: {tag}"
    );
}

#[tokio::test]
async fn refused_device_form_marks_the_field_at_fault() {
    let app = TestApp::builder().file_database().build().await;

    let (status, page) = submit(
        &app.router,
        "/settings/devices",
        "name=My+Reader&email=bad&kind=kobo",
        "en",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        page.contains("Could not save: the email address is not valid."),
        "{page}"
    );
    assert_refused(&page, "dev-email", "form-error", true);
    assert_accepted(&page, "dev-name");
    assert_accepted(&page, "dev-kind");

    let (status, page) = submit(
        &app.router,
        "/settings/devices",
        "name=+&email=kobo%40example.com&kind=kobo",
        "fr",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        page.contains("Enregistrement impossible : le champ nom de la liseuse est obligatoire."),
        "{page}"
    );
    assert_refused(&page, "dev-name", "form-error", true);
    assert_accepted(&page, "dev-email");

    let (status, page) = submit(
        &app.router,
        "/settings/devices",
        "name=Reader&email=kobo%40example.com&kind=nook",
        "en",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_refused(&page, "dev-kind", "form-error", true);
    assert_accepted(&page, "dev-email");

    app.state
        .create_device_use_case
        .execute(
            "Kitchen Kindle",
            "taken@kindle.com",
            domain::DeviceKind::Kindle,
        )
        .await
        .unwrap();
    for language in ["en", "fr"] {
        let (status, page) = submit(
            &app.router,
            "/settings/devices",
            "name=Other&email=taken%40kindle.com&kind=kindle",
            language,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_refused(&page, "dev-email", "form-error", true);
        assert_accepted(&page, "dev-name");
    }

    let page = String::from_utf8(
        app.router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/settings/devices")
                    .header(header::ACCEPT, BROWSER_ACCEPT)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert_accepted(&page, "dev-name");
    assert_accepted(&page, "dev-email");
}

#[tokio::test]
async fn refused_smtp_form_marks_the_field_at_fault() {
    let app = TestApp::builder().file_database().build().await;
    let base = "host=smtp.example.com&username=u&password=p&sender_name=F";

    let (status, page) = submit(
        &app.router,
        "/settings/smtp",
        &format!("{base}&encryption=StartTls&port=99999&sender_email=s%40example.com"),
        "en",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_refused(&page, "smtp_port", "form-error", true);
    assert_accepted(&page, "smtp_host");
    assert_accepted(&page, "smtp_sender_email");

    let (status, page) = submit(
        &app.router,
        "/settings/smtp",
        &format!("{base}&encryption=StartTls&port=587&sender_email=nope"),
        "fr",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        page.contains(
            "Enregistrement impossible : l'adresse e-mail d'expédition n'est pas valide."
        ),
        "{page}"
    );
    assert_refused(&page, "smtp_sender_email", "form-error", true);
    assert_accepted(&page, "smtp_port");

    let (status, page) = submit(
        &app.router,
        "/settings/smtp",
        &format!("{base}&encryption=Pigeon&port=587&sender_email=s%40example.com"),
        "en",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_refused(&page, "smtp_encryption", "form-error", true);
    assert_accepted(&page, "smtp_sender_email");

    let (status, page) = submit(&app.router, "/settings/smtp", "host=+&username=u&password=p&sender_name=F&encryption=StartTls&port=587&sender_email=s%40example.com", "fr").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_refused(&page, "smtp_host", "form-error", true);
    assert_accepted(&page, "smtp_username");
}

#[tokio::test]
async fn refused_login_marks_the_credentials_and_focuses_the_username() {
    let app = TestApp::builder().file_database().build().await;

    for language in ["en", "fr"] {
        let body = format!("next=%2F&username={TEST_ADMIN_USERNAME}&password=wrong-password");
        let (status, page) = submit(&app.anonymous_router, "/login", &body, language).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_refused(&page, "login-username", "login-error", true);
        assert_refused(&page, "login-password", "login-error", false);
        assert!(
            tag_with_id(&page, "login-username")
                .contains(&format!("value=\"{TEST_ADMIN_USERNAME}\"")),
            "{page}"
        );
    }

    let (status, page) = submit(
        &app.anonymous_router,
        "/login",
        "next=%2F&username=someone",
        "fr",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_accepted(&page, "login-username");
    assert_refused(&page, "login-password", "login-error", true);
}
