mod support;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use support::hostile_packages::calibre_custom_column_epub;
use support::{upload_epub, TestApp};
use tower::ServiceExt;

#[tokio::test]
async fn a_calibre_custom_column_is_measured_after_unescaping_its_attribute() {
    let app = TestApp::builder().file_database().build().await;
    let epub = calibre_custom_column_epub("Long Custom Column", 2_000);

    upload_epub(&app, epub).await;

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .header("Accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8(body.to_vec())
        .unwrap()
        .contains("Long Custom Column"));
}
