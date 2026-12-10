mod support;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, RETRY_AFTER};
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use base64::prelude::*;
use http_body_util::BodyExt;
use support::{TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

const MAX_FAILURES: u32 = 5;

async fn json_login(router: &Router, password: &str) -> Response<Body> {
    let body = serde_json::json!({ "username": TEST_ADMIN_USERNAME, "password": password });
    router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("Content-Type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn exhaust_attempts(router: &Router) {
    for _ in 0..MAX_FAILURES {
        assert_eq!(
            json_login(router, "wrong-password").await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
}

fn retry_after_seconds(response: &Response<Body>) -> u64 {
    response
        .headers()
        .get(RETRY_AFTER)
        .expect("Retry-After header")
        .to_str()
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn json_login_is_locked_after_repeated_failures_even_with_the_right_password() {
    let app = TestApp::new().await;
    exhaust_attempts(&app.anonymous_router).await;

    let locked = json_login(&app.anonymous_router, TEST_ADMIN_PASSWORD).await;
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
    let wait = retry_after_seconds(&locked);
    assert!((1..=15 * 60).contains(&wait));
    assert!(locked.headers().get("set-cookie").is_none());
}

#[tokio::test]
async fn login_form_renders_a_translated_lockout_message() {
    let app = TestApp::new().await;
    exhaust_attempts(&app.anonymous_router).await;

    let body = format!("username={TEST_ADMIN_USERNAME}&password={TEST_ADMIN_PASSWORD}");
    let response = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Cookie", "foxing_lang=en")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(retry_after_seconds(&response) > 0);
    let html = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("Too many failed attempts"));
}

#[tokio::test]
async fn opds_basic_auth_shares_the_same_lockout() {
    let app = TestApp::new().await;
    exhaust_attempts(&app.anonymous_router).await;

    let credentials =
        BASE64_STANDARD.encode(format!("{TEST_ADMIN_USERNAME}:{TEST_ADMIN_PASSWORD}"));
    let response = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header(AUTHORIZATION, format!("Basic {credentials}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(retry_after_seconds(&response) > 0);
}

#[tokio::test]
async fn existing_sessions_keep_working_while_the_username_is_locked() {
    let app = TestApp::new().await;
    exhaust_attempts(&app.anonymous_router).await;

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["authenticated"], true);
}
