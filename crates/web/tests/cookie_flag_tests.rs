mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::{TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

async fn login_cookie(app: &TestApp, forwarded_proto: Option<&str>) -> String {
    let mut builder = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header("Content-Type", "application/json");
    if let Some(proto) = forwarded_proto {
        builder = builder.header("X-Forwarded-Proto", proto);
    }
    let body = format!(
        "{{\"username\":\"{TEST_ADMIN_USERNAME}\",\"password\":\"{TEST_ADMIN_PASSWORD}\"}}"
    );
    let response = app
        .anonymous_router
        .clone()
        .oneshot(builder.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn session_cookie_is_secure_only_when_the_request_arrived_over_https() {
    let app = TestApp::new().await;

    let plain = login_cookie(&app, None).await;
    assert!(!plain.contains("Secure"), "{plain}");

    let proxied = login_cookie(&app, Some("https")).await;
    assert!(proxied.contains("; Secure"), "{proxied}");
    assert!(proxied.contains("HttpOnly"));

    let proxied_chain = login_cookie(&app, Some("HTTPS, http")).await;
    assert!(proxied_chain.contains("; Secure"), "{proxied_chain}");

    let downgraded = login_cookie(&app, Some("http")).await;
    assert!(!downgraded.contains("Secure"), "{downgraded}");
}
