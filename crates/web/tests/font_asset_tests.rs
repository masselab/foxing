mod support;

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;

const WOFF2_SIGNATURE: &[u8] = b"wOF2";
const FONT_PATH: &str = "/assets/epilogue-latin.woff2";

async fn fetch_anonymously(app: &TestApp, uri: &str) -> axum::http::Response<Body> {
    app.anonymous_router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn interface_font_is_served_to_visitors_without_a_session() {
    let app = TestApp::new().await;
    let response = fetch_anonymously(&app, FONT_PATH).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get(CONTENT_TYPE).unwrap(), "font/woff2");
    assert!(response.headers().contains_key(CACHE_CONTROL));
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(body.starts_with(WOFF2_SIGNATURE));
}

#[tokio::test]
async fn stylesheet_declares_the_served_interface_font() {
    let app = TestApp::new().await;
    let response = fetch_anonymously(&app, "/assets/app.css").await;
    let stylesheet = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(stylesheet.contains("@font-face"));
    assert!(stylesheet.contains(&format!("url(\"{FONT_PATH}\") format(\"woff2\")")));
}
