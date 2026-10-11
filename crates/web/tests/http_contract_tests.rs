mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::{TestApp, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

async fn send(app: &TestApp, request: Request<Body>) -> (StatusCode, String, String) {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let body = String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    (status, content_type, body)
}

fn json_post(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn error_of(body: &str) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or_else(|_| panic!("not JSON: {body}"));
    parsed["error"].as_str().unwrap_or_else(|| panic!("no error field: {body}")).to_string()
}

#[tokio::test]
async fn unknown_device_kind_is_rejected_instead_of_saved_as_generic() {
    let app = TestApp::new().await;
    let (status, _, body) = send(
        &app,
        json_post("/api/devices", r#"{"name":"Palm","email":"palm@pilot.com","kind":"palmpilot"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(error_of(&body).contains("palmpilot"));
    assert!(app.state.list_devices_use_case.execute().await.unwrap().is_empty());

    let (status, _, body) = send(
        &app,
        json_post("/api/devices", r#"{"name":"Other","email":"other@reader.com","kind":"generic"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn duplicate_username_is_a_conflict() {
    let app = TestApp::new().await;
    let payload = format!(r#"{{"username":"{TEST_ADMIN_USERNAME}","password":"another-password"}}"#);
    let (status, _, body) = send(&app, json_post("/api/auth/register", &payload)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(error_of(&body), "Username already taken");
}
