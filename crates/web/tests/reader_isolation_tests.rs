mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::MessageSigner;
use http_body_util::BodyExt;
use infrastructure::crypto::{AppSecret, HmacSigner};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use uuid::Uuid;
use web::reader_limits::ReaderClient;
use web::routes::reader_content::{
    issue_grant, sanitize_chapter_html, verify_grant, READER_GRANT_TTL_SECONDS,
};

const HOSTILE_CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head>
<body onload="fetch('/api/plugins/upload')"><p>Chapter text</p>
<script>document.cookie</script><a href="javascript:alert(1)">x</a></body></html>"#;

fn hostile_epub() -> Vec<u8> {
    minimal_epub("Isolation Probe", "Red Team", HOSTILE_CHAPTER)
}

async fn upload_hostile_book(app: &TestApp) -> Uuid {
    upload_epub(app, hostile_epub()).await
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn chapter_redirects_to_sandboxed_grant_url_served_without_cookies() {
    let app = TestApp::new().await;
    let file_id = upload_hostile_book(&app).await;

    let redirect = app
        .router
        .clone()
        .oneshot(get(&format!(
            "/api/books/{file_id}/chapter-html/0?theme=sepia&font=20"
        )))
        .await
        .unwrap();
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = redirect
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(location.starts_with("/reader-content/"), "{location}");
    assert!(
        location.ends_with("/sepia.20/OEBPS/ch1.xhtml"),
        "{location}"
    );

    let content = app
        .anonymous_router
        .clone()
        .oneshot(get(&location))
        .await
        .unwrap();
    assert_eq!(content.status(), StatusCode::OK);
    let headers = content.headers().clone();
    let policy = headers
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(policy.starts_with("sandbox allow-same-origin;"));
    assert!(!policy.contains("allow-scripts"));
    assert!(policy.contains("default-src 'none'"));
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");

    let html = String::from_utf8(
        content
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("Chapter text"));
    assert!(html.contains("#f4ecd8"));
    assert!(html.contains("font-size: 20px"));
    assert!(!html.to_lowercase().contains("<script"));
    assert!(!html.contains("onload"));
    assert!(!html.contains("javascript:"));
}

#[tokio::test]
async fn tampered_or_foreign_grants_are_refused() {
    let app = TestApp::new().await;
    let file_id = upload_hostile_book(&app).await;
    let foreign_signer = HmacSigner::new(
        &AppSecret::from_passphrase("a-completely-different-app-secret-value").unwrap(),
        "reader-grant",
    );
    let forged = issue_grant(
        &foreign_signer,
        file_id,
        &ReaderClient::Anonymous,
        Uuid::new_v4(),
        0,
        chrono::Utc::now().timestamp(),
    );

    let response = app
        .anonymous_router
        .clone()
        .oneshot(get(&format!(
            "/reader-content/{forged}/dark.18/OEBPS/ch1.xhtml"
        )))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn authenticated_content_route_is_isolated_too() {
    let app = TestApp::new().await;
    let file_id = upload_hostile_book(&app).await;
    let response = app
        .router
        .clone()
        .oneshot(get(&format!(
            "/api/books/{file_id}/content/OEBPS/ch1.xhtml"
        )))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response
        .headers()
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("sandbox allow-same-origin;"));
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());
}

#[test]
fn grants_expire_and_bind_to_their_file() {
    let signer = HmacSigner::new(
        &AppSecret::from_passphrase("reader-grant-unit-test-secret-0123456789").unwrap(),
        "reader-grant",
    );
    let file_id = Uuid::new_v4();
    let issued_at = 1_800_000_000;
    let holder = ReaderClient::Account(Uuid::new_v4());
    let view_id = Uuid::new_v4();
    let grant = issue_grant(&signer, file_id, &holder, view_id, 7, issued_at);

    let verified = verify_grant(&signer, &grant, issued_at + 60).unwrap();
    assert_eq!(verified.file_id, file_id);
    assert_eq!(verified.holder, holder);
    assert_eq!(verified.view_id, view_id);
    assert_eq!(verified.turn, 7);
    assert!(verify_grant(&signer, &grant, issued_at + READER_GRANT_TTL_SECONDS).is_err());

    let other_file = Uuid::new_v4().simple().to_string();
    let (_, rest) = grant.split_once('.').unwrap();
    assert!(verify_grant(&signer, &format!("{other_file}.{rest}"), issued_at + 60).is_err());

    let unbound_payload = format!(
        "{}.{}",
        file_id.simple(),
        issued_at + READER_GRANT_TTL_SECONDS
    );
    let unbound = format!("{unbound_payload}.{}", signer.sign(&unbound_payload));
    assert!(verify_grant(&signer, &unbound, issued_at + 60).is_err());

    let other_view = Uuid::new_v4().simple().to_string();
    let (payload, signature) = grant.rsplit_once('.').unwrap();
    let (before_turn, turn) = payload.rsplit_once('.').unwrap();
    let (before_view, _) = before_turn.rsplit_once('.').unwrap();
    assert!(verify_grant(
        &signer,
        &format!("{before_view}.{other_view}.{turn}.{signature}"),
        issued_at + 60
    )
    .is_err());
    assert!(verify_grant(
        &signer,
        &format!("{before_turn}.8.{signature}"),
        issued_at + 60
    )
    .is_err());

    let without_turn = before_turn;
    let unturned = format!("{without_turn}.{}", signer.sign(without_turn));
    assert!(verify_grant(&signer, &unturned, issued_at + 60).is_err());
}

#[test]
fn sanitizer_strips_scripts_handlers_and_script_urls() {
    let cleaned = sanitize_chapter_html(
        r#"<p onclick='x()' ONMOUSEOVER=y>t</p><SCRIPT type="text/javascript">evil()</SCRIPT><script src="a.js"/><img src=" javascript:alert(1)">"#,
    );
    assert_eq!(cleaned, r##"<p>t</p><img src="#">"##);
}
