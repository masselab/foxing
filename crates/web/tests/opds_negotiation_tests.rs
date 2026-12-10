mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7";
const FIREFOX_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const SAFARI_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const LEGACY_FIREFOX_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";

async fn content_type_for(
    app: &TestApp,
    uri: &str,
    accept: Option<&str>,
) -> (StatusCode, String, String) {
    let mut request = Request::builder().uri(uri);
    if let Some(accept) = accept {
        request = request.header("Accept", accept);
    }
    let response = app
        .router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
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
    (status, content_type, body)
}

#[tokio::test]
async fn real_browser_accept_headers_get_the_html_portal() {
    let app = TestApp::new().await;
    for accept in [
        CHROME_ACCEPT,
        FIREFOX_ACCEPT,
        SAFARI_ACCEPT,
        LEGACY_FIREFOX_ACCEPT,
    ] {
        let (status, content_type, body) = content_type_for(&app, "/opds", Some(accept)).await;
        assert_eq!(status, StatusCode::OK, "{accept}");
        assert!(
            content_type.starts_with("text/html"),
            "{accept} got {content_type}"
        );
        assert!(
            body.contains("kindle-addr-display"),
            "{accept} did not get the portal"
        );
    }
}

#[tokio::test]
async fn opds_client_accept_headers_get_the_atom_feed() {
    let app = TestApp::new().await;
    for accept in [
        None,
        Some("*/*"),
        Some("application/atom+xml"),
        Some("application/atom+xml;profile=opds-catalog;kind=navigation"),
        Some("application/atom+xml, application/xml;q=0.9, */*;q=0.8"),
        Some("application/atom+xml,text/html;q=0.5"),
        Some("application/xml,text/html;q=0.9"),
        Some("text/html;q=0,application/atom+xml"),
    ] {
        let (status, content_type, body) = content_type_for(&app, "/opds", accept).await;
        assert_eq!(status, StatusCode::OK, "{accept:?}");
        assert!(
            content_type.starts_with("application/atom+xml"),
            "{accept:?} got {content_type}"
        );
        assert!(body.contains("<feed"), "{accept:?} did not get a feed");
    }
}

#[tokio::test]
async fn explicit_xml_format_overrides_a_browser_accept_header() {
    let app = TestApp::new().await;
    let (_, content_type, _) =
        content_type_for(&app, "/opds?format=xml", Some(CHROME_ACCEPT)).await;
    assert!(content_type.starts_with("application/atom+xml"));
}

#[tokio::test]
async fn header_ereader_link_opens_the_portal_and_kindle_guide_names_the_kindle_address() {
    let app = TestApp::new().await;
    let (_, _, catalog) = content_type_for(&app, "/", Some(CHROME_ACCEPT)).await;
    assert!(catalog.contains("href=\"/opds/portal\""));
    assert!(!catalog.contains("href=\"/opds\""));

    let (_, _, portal) = content_type_for(&app, "/opds/portal?lang=en", Some(CHROME_ACCEPT)).await;
    assert!(portal.contains("In the Kindle browser, type this address: "));
    assert!(portal.contains("http://localhost/kindle"));
}
