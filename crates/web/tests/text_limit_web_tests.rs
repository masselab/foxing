mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::reader_fixtures::epub_with_extra;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use zip::CompressionMethod;

const CHAPTER: &str = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>x</p></body></html>";

async fn upload(app: &TestApp, epub: Vec<u8>) -> (StatusCode, String) {
    let boundary = "limit-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"limit.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn epub_with_description(description: &str) -> Vec<u8> {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Described</dc:title><dc:creator>Describer</dc:creator><dc:identifier id="id">described</dc:identifier><dc:description>{description}</dc:description></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#
    );
    epub_with_extra(&[("OEBPS/content.opf", CompressionMethod::Deflated, opf.as_bytes())])
}

async fn stored_books(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM books").fetch_one(&app.pool).await.unwrap()
}

#[tokio::test]
async fn upload_refuses_titles_authors_and_descriptions_above_the_length_limits_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let cases = [
        (minimal_epub(&"T".repeat(513), "Author", CHAPTER), "Book title is longer than 512 characters"),
        (minimal_epub(&"T".repeat(4 * 1024 * 1024 - 8192), "Author", CHAPTER), "Book title is longer than 512 characters"),
        (minimal_epub("Title", &"A".repeat(257), CHAPTER), "Author name is longer than 256 characters"),
        (epub_with_description(&"word ".repeat(13_108)), "Book description is longer than 65536 characters"),
    ];
    for (epub, expected) in cases {
        let (status, message) = upload(&app, epub).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{expected}");
        assert!(message.contains(expected) && message.len() < 1024, "{message:.300}");
    }
    assert_eq!(stored_books(&app).await, 0);

    let (status, body) = upload(&app, minimal_epub(&"\u{e9}".repeat(512), &"A".repeat(256), CHAPTER)).await;
    assert_eq!(status, StatusCode::CREATED, "{body:.300}");
    let (status, body) = upload(&app, epub_with_description(&"d".repeat(65_536))).await;
    assert_eq!(status, StatusCode::CREATED, "{body:.300}");
}

async fn edit(app: &TestApp, book_id: &str, payload: serde_json::Value) -> StatusCode {
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/books/{book_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn edits_above_the_length_limits_are_refused_and_change_nothing() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Original", "Original Author", CHAPTER)).await;
    let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();

    let long_title = serde_json::json!({ "title": "T".repeat(513), "author_name": "Original Author" });
    assert_eq!(edit(&app, &book_id, long_title).await, StatusCode::BAD_REQUEST);
    let long_author = serde_json::json!({ "title": "Original", "author_name": "A".repeat(257) });
    assert_eq!(edit(&app, &book_id, long_author).await, StatusCode::BAD_REQUEST);

    let stored: (String, String) = sqlx::query_as(
        "SELECT books.title, authors.name FROM books JOIN authors ON authors.id = books.author_id WHERE books.id = ?",
    )
    .bind(&book_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(stored, ("Original".to_string(), "Original Author".to_string()));
    let authors: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM authors").fetch_one(&app.pool).await.unwrap();
    assert_eq!(authors, 1);

    let at_limit = serde_json::json!({ "title": "T".repeat(512), "author_name": "A".repeat(256) });
    assert_eq!(edit(&app, &book_id, at_limit).await, StatusCode::OK);
}
