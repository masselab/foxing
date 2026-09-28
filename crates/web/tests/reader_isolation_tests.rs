mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::crypto::{AppSecret, HmacSigner};
use serde_json::Value;
use std::io::Write;
use support::TestApp;
use tower::ServiceExt;
use uuid::Uuid;
use web::routes::reader_content::{
    issue_grant, sanitize_chapter_html, verify_grant, READER_GRANT_TTL_SECONDS,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const HOSTILE_CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head>
<body onload="fetch('/api/plugins/upload')"><p>Chapter text</p>
<script>document.cookie</script><a href="javascript:alert(1)">x</a></body></html>"#;

fn hostile_epub() -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer
        .start_file("META-INF/container.xml", deflated)
        .unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    writer.start_file("OEBPS/content.opf", deflated).unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Isolation Probe</dc:title><dc:creator>Red Team</dc:creator><dc:identifier id="id">probe</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#)
        .unwrap();
    writer.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
    writer.write_all(HOSTILE_CHAPTER.as_bytes()).unwrap();
    writer.finish().unwrap().into_inner()
}

async fn upload_hostile_book(app: &TestApp) -> Uuid {
    let boundary = "isolation-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"probe.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").as_bytes());
    body.extend_from_slice(&hostile_epub());
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let json: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    Uuid::parse_str(json["file_ids"][0].as_str().unwrap()).unwrap()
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
    assert!(policy.starts_with("sandbox;"));
    assert!(policy.contains("default-src 'none'"));
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert!(headers
        .get("cache-control")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("private"));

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
    let forged = issue_grant(&foreign_signer, file_id, chrono::Utc::now().timestamp());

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
        .starts_with("sandbox;"));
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
    let grant = issue_grant(&signer, file_id, issued_at);

    assert_eq!(
        verify_grant(&signer, &grant, issued_at + 60).unwrap(),
        file_id
    );
    assert!(verify_grant(&signer, &grant, issued_at + READER_GRANT_TTL_SECONDS).is_err());

    let other_file = Uuid::new_v4().simple().to_string();
    let (_, rest) = grant.split_once('.').unwrap();
    assert!(verify_grant(&signer, &format!("{other_file}.{rest}"), issued_at + 60).is_err());
}

#[test]
fn sanitizer_strips_scripts_handlers_and_script_urls() {
    let cleaned = sanitize_chapter_html(
        r#"<p onclick='x()' ONMOUSEOVER=y>t</p><SCRIPT type="text/javascript">evil()</SCRIPT><script src="a.js"/><img src=" javascript:alert(1)">"#,
    );
    assert_eq!(cleaned, r##"<p>t</p><img src="#">"##);
}
