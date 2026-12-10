mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7";

async fn answer(router: &Router, uri: &str, accept: &str) -> (StatusCode, String, String) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(header::ACCEPT, accept)
                .header(header::COOKIE, "foxing_lang=en")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_string())
        .unwrap_or_default();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        content_type,
        String::from_utf8_lossy(&body).into_owned(),
    )
}

async fn delete_stored_file(app: &TestApp, file_id: uuid::Uuid) {
    let stored = app
        .state
        .file_repo
        .get_by_id(file_id)
        .await
        .unwrap()
        .unwrap();
    let local_path = app
        .state
        .file_storage
        .get_local_path(&stored.file_path)
        .unwrap();
    std::fs::remove_file(local_path).unwrap();
}

fn pdf_document() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj\n<< /Title (Missing Pdf) /Author (Fixture Author) >>\nendobj\ntrailer\n<< >>\n%%EOF".to_vec()
}

async fn upload_pdf(app: &TestApp, pdf: &[u8]) -> uuid::Uuid {
    let boundary = "missing-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"missing.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    body.extend_from_slice(pdf);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ACCEPT, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    uuid::Uuid::parse_str(json["file_ids"][0].as_str().unwrap()).unwrap()
}

fn assert_not_found_without_server_path(app: &TestApp, uri: &str, status: StatusCode, body: &str) {
    assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
    let library = app.dir.path().to_string_lossy().into_owned();
    assert!(
        !body.contains(&library),
        "{uri} leaked a server path: {body}"
    );
}

#[tokio::test]
async fn a_missing_epub_file_is_404_on_reader_chapter_and_download_routes() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub("Gone Book", "Fixture Author", "<p>one</p>"),
    )
    .await;
    delete_stored_file(&app, file_id).await;

    let (status, content_type, body) =
        answer(&app.router, &format!("/reader/{file_id}"), CHROME_ACCEPT).await;
    assert_not_found_without_server_path(&app, "/reader (browser)", status, &body);
    assert!(
        content_type.starts_with("text/html"),
        "reader page answered {content_type}: {body}"
    );
    assert!(
        body.contains("Page not found"),
        "reader page is not the 404 page: {body}"
    );

    for uri in [
        format!("/reader/{file_id}"),
        format!("/api/books/{file_id}/chapter/0"),
        format!("/api/books/{file_id}/chapter-html/0"),
        format!("/api/books/{file_id}/download"),
        format!("/api/books/{file_id}/stream"),
    ] {
        let (status, content_type, body) = answer(&app.router, &uri, "application/json").await;
        assert_not_found_without_server_path(&app, &uri, status, &body);
        assert!(
            content_type.starts_with("application/json"),
            "{uri} answered {content_type}"
        );
    }
}

#[tokio::test]
async fn a_missing_pdf_file_is_404_on_reader_and_download_routes() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_pdf(&app, &pdf_document()).await;
    delete_stored_file(&app, file_id).await;

    let (status, content_type, body) =
        answer(&app.router, &format!("/reader/{file_id}"), CHROME_ACCEPT).await;
    assert_not_found_without_server_path(&app, "/reader (browser)", status, &body);
    assert!(
        content_type.starts_with("text/html"),
        "reader page answered {content_type}: {body}"
    );
    assert!(
        body.contains("Page not found"),
        "reader page is not the 404 page: {body}"
    );

    let (status, content_type, body) = answer(
        &app.router,
        &format!("/reader/{file_id}"),
        "application/json",
    )
    .await;
    assert_not_found_without_server_path(&app, "/reader (json)", status, &body);
    assert!(
        content_type.starts_with("application/json"),
        "reader page answered {content_type}: {body}"
    );

    for uri in [
        format!("/api/books/{file_id}/download"),
        format!("/api/books/{file_id}/stream"),
    ] {
        let (status, _, body) = answer(&app.router, &uri, "application/json").await;
        assert_not_found_without_server_path(&app, &uri, status, &body);
    }
}
