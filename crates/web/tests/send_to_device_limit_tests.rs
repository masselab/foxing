mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{Book, BookFile, BookFormat, MAX_DEVICE_DELIVERY_BYTES};
use support::TestApp;
use tower::ServiceExt;

#[tokio::test]
async fn oversized_book_is_refused_before_its_file_is_read() {
    let app = TestApp::new().await;
    let author = app.author_repo.get_or_create("Heavy Author").await.unwrap();
    let book = Book::new(
        "Heavy Book",
        vec![domain::Contributor::author(author.clone())],
        None,
        None,
    )
    .unwrap();
    app.state.book_repo.insert(&book).await.unwrap();
    let never_written = BookFile::new(
        book.id,
        BookFormat::Pdf,
        "library/Heavy Author/Heavy Book/never-written.pdf".to_string(),
        MAX_DEVICE_DELIVERY_BYTES + 1,
    )
    .unwrap();
    support::store_book_file(&app, &never_written).await;

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/send-to-device", never_written.id))
                .header("Content-Type", "application/json")
                .body(Body::from(r#"{"recipient_email":"reader@kindle.com"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
