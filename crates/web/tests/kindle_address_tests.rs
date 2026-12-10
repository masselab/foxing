mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{session_cookie, TestApp};
use tower::ServiceExt;
use web::routes::app_router;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8";
const PORTAL_PATHS: [&str; 2] = ["/kindle", "/opds/portal"];

async fn portal(router: &Router, path: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
    let mut request = Request::builder()
        .uri(path)
        .header(header::ACCEPT, CHROME_ACCEPT);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

fn address_badge(address: &str) -> String {
    format!("id=\"kindle-addr-display\" class=\"code-badge\">{address}</code>")
}

#[tokio::test]
async fn the_portal_html_carries_the_kindle_address_of_the_requested_host() {
    let app = TestApp::new().await;
    for path in PORTAL_PATHS {
        let (status, html) = portal(&app.router, path, &[("host", "library.example:8443")]).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(
            html.contains(&address_badge("http://library.example:8443/kindle")),
            "{path}: {html}"
        );
        assert!(
            !html.contains("http://.../kindle"),
            "{path} still renders a placeholder"
        );
    }
}

#[tokio::test]
async fn the_portal_uses_https_behind_a_tls_proxy() {
    let app = TestApp::new().await;
    let (status, html) = portal(
        &app.router,
        "/kindle",
        &[
            ("host", "books.example.org"),
            ("x-forwarded-proto", "https"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains(&address_badge("https://books.example.org/kindle")),
        "{html}"
    );
}

#[tokio::test]
async fn the_portal_rejects_a_request_without_a_usable_host() {
    let app = TestApp::new().await;
    let without_default_host = app_router(app.state.clone());
    let cookie = session_cookie(app.admin_session.as_deref().expect("admin session"));
    let (missing, _) = portal(&without_default_host, "/kindle", &[("cookie", &cookie)]).await;
    assert_eq!(missing, StatusCode::BAD_REQUEST);
    for hostile in ["evil.example/<script>", "a b", "", "host\"onmouseover"] {
        let (status, html) = portal(
            &without_default_host,
            "/kindle",
            &[("cookie", &cookie), ("host", hostile)],
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{hostile:?}: {html}");
    }
}
