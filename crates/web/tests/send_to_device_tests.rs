mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{Book, BookFile, BookFormat};
use http_body_util::BodyExt;
use serde_json::Value;
use std::fs::File;
use std::io::Write;
use support::TestApp;
use tower::ServiceExt;

fn create_sample_epub(path: &std::path::Path) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.finish().unwrap();
}

async fn setup_app() -> (TestApp, BookFile) {
    let app = TestApp::new().await;

    let author = app.author_repo.get_or_create("Victor Hugo").await.unwrap();
    let book = Book::new(
        "Les Miserables",
        vec![domain::Contributor::author(author.clone())],
        None,
        None,
    )
    .unwrap();
    app.state.book_repo.insert(&book).await.unwrap();

    let epub_disk_path = app.dir.path().join("books").join("miserables.epub");
    std::fs::create_dir_all(epub_disk_path.parent().unwrap()).unwrap();
    create_sample_epub(&epub_disk_path);

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "books/miserables.epub".to_string(),
        100,
    )
    .unwrap();
    support::store_book_file(&app, &book_file).await;

    (app, book_file)
}

#[tokio::test]
async fn test_send_book_to_device_success_flow() {
    let (test_app, book_file) = setup_app().await;
    let app = test_app.router.clone();

    let payload = serde_json::json!({
        "recipient_email": "mon_kindle@kindle.com"
    });

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/send-to-device", book_file.id))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let res_json: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(res_json["recipient_email"], "mon_kindle@kindle.com");
    assert_eq!(res_json["book_title"], "Les Miserables");
    assert_eq!(res_json["format"], "Epub");
    let stored_size = std::fs::metadata(test_app.dir.path().join(&book_file.file_path))
        .unwrap()
        .len();
    assert_eq!(res_json["bytes_sent"].as_u64().unwrap(), stored_size);

    let outgoing_dir = test_app.dir.path().join("outgoing");
    assert!(outgoing_dir.exists());
    let entries: Vec<_> = std::fs::read_dir(outgoing_dir).unwrap().collect();
    assert!(!entries.is_empty());
}

#[tokio::test]
async fn a_stored_file_larger_than_the_delivery_limit_is_refused_even_when_its_record_says_small() {
    let (test_app, book_file) = setup_app().await;
    let stored_path = test_app.dir.path().join(&book_file.file_path);
    File::options()
        .write(true)
        .open(&stored_path)
        .unwrap()
        .set_len(domain::MAX_DEVICE_DELIVERY_BYTES + 1)
        .unwrap();

    let (status, body) = post_json(
        &test_app,
        format!("/api/books/{}/send-to-device", book_file.id),
        serde_json::json!({ "recipient_email": "mon_kindle@kindle.com" }),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("maximum email size"),
        "{body}"
    );
    let outgoing_dir = test_app.dir.path().join("outgoing");
    assert!(!outgoing_dir.exists() || std::fs::read_dir(outgoing_dir).unwrap().next().is_none());
}

#[tokio::test]
async fn test_send_book_to_device_invalid_email() {
    let (test_app, book_file) = setup_app().await;
    let app = test_app.router.clone();

    let payload = serde_json::json!({
        "recipient_email": "notanemail"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/send-to-device", book_file.id))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_send_book_to_device_not_found() {
    let (test_app, _) = setup_app().await;
    let app = test_app.router.clone();

    let payload = serde_json::json!({
        "recipient_email": "mon_kindle@kindle.com"
    });

    let fake_id = uuid::Uuid::new_v4();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{fake_id}/send-to-device"))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

async fn post_json(app: &TestApp, uri: String, payload: Value) -> (StatusCode, Value) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn send_without_smtp_reports_a_typed_not_configured_error_and_spools_nothing() {
    let test_app = TestApp::builder().smtp_delivery().build().await;
    let author = test_app
        .author_repo
        .get_or_create("Victor Hugo")
        .await
        .unwrap();
    let book = Book::new(
        "Les Miserables",
        vec![domain::Contributor::author(author.clone())],
        None,
        None,
    )
    .unwrap();
    test_app.state.book_repo.insert(&book).await.unwrap();
    let disk_path = test_app.dir.path().join("books").join("miserables.epub");
    std::fs::create_dir_all(disk_path.parent().unwrap()).unwrap();
    create_sample_epub(&disk_path);
    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "books/miserables.epub".to_string(),
        100,
    )
    .unwrap();
    support::store_book_file(&test_app, &book_file).await;

    let (status, body) = post_json(
        &test_app,
        format!("/api/books/{}/send-to-device", book_file.id),
        serde_json::json!({ "recipient_email": "mon_kindle@kindle.com" }),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "smtp_not_configured");
    assert!(body["error"].as_str().unwrap().contains("/settings/smtp"));
    assert!(body.get("bytes_sent").is_none());
    assert!(!test_app.dir.path().join("outgoing").exists());
}

#[tokio::test]
async fn smtp_test_without_any_configuration_reports_the_same_typed_error() {
    let test_app = TestApp::builder().smtp_delivery().build().await;
    let (status, body) = post_json(
        &test_app,
        "/api/settings/smtp/test".to_string(),
        serde_json::json!({ "test_recipient": "mon_kindle@kindle.com" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "smtp_not_configured");
}
