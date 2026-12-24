use crate::support::{minimal_epub, TestApp};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

fn multipart_upload(uri: &str, file_name: &str, payload: &[u8], complete: bool) -> Request<Body> {
    let boundary = "failure-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(payload);
    if complete {
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    }
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap()
}

fn entries_under(path: &std::path::Path) -> Vec<String> {
    match std::fs::read_dir(path) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[tokio::test]
async fn rolled_back_upload_leaves_no_author_directory() {
    let app = TestApp::builder().file_database().build().await;
    sqlx::query("CREATE TRIGGER refuse_files BEFORE INSERT ON book_files BEGIN SELECT RAISE(ABORT, 'refused'); END;")
        .execute(&app.pool)
        .await
        .unwrap();

    let response = app
        .router
        .clone()
        .oneshot(multipart_upload(
            "/api/books/upload",
            "rollback.epub",
            &minimal_epub(
                "Rolled Back",
                "Lonely Author",
                "<html><body><p>x</p></body></html>",
            ),
            true,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        entries_under(&app.dir.path().join("library")).is_empty(),
        "{:?}",
        entries_under(&app.dir.path().join("library"))
    );
    assert!(entries_under(&app.dir.path().join("tmp")).is_empty());
}

#[tokio::test]
async fn rollback_keeps_an_author_directory_that_holds_other_books() {
    let app = TestApp::builder().file_database().build().await;
    crate::support::upload_epub(
        &app,
        minimal_epub(
            "Kept",
            "Shared Author",
            "<html><body><p>kept</p></body></html>",
        ),
    )
    .await;
    sqlx::query("CREATE TRIGGER refuse_files BEFORE INSERT ON book_files BEGIN SELECT RAISE(ABORT, 'refused'); END;")
        .execute(&app.pool)
        .await
        .unwrap();

    let response = app
        .router
        .clone()
        .oneshot(multipart_upload(
            "/api/books/upload",
            "second.epub",
            &minimal_epub(
                "Refused",
                "Shared Author",
                "<html><body><p>refused</p></body></html>",
            ),
            true,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        entries_under(&app.dir.path().join("library/Shared Author")),
        vec!["Kept".to_string()]
    );
}

#[tokio::test]
async fn interrupted_book_upload_is_a_client_error_without_leftovers() {
    let app = TestApp::builder().file_database().build().await;
    let epub = minimal_epub(
        "Cut Short",
        "Some Author",
        "<html><body><p>x</p></body></html>",
    );

    let response = app
        .router
        .clone()
        .oneshot(multipart_upload(
            "/api/books/upload",
            "cut.epub",
            &epub[..epub.len() / 2],
            false,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(entries_under(&app.dir.path().join("tmp")).is_empty());
    assert!(entries_under(&app.dir.path().join("library")).is_empty());
}

#[tokio::test]
async fn rejected_pdf_upload_reports_no_server_path() {
    let app = TestApp::builder().file_database().build().await;
    let library_root = app.dir.path().to_string_lossy().into_owned();

    for (file_name, payload) in [
        (
            "not-a-pdf.pdf",
            b"plain text pretending to be a PDF".to_vec(),
        ),
        (
            "Some Author - Some Title.pdf",
            format!("%PDF-1.4\n<< /Title ({}) >>\n%%EOF\n", "T".repeat(600)).into_bytes(),
        ),
    ] {
        let response = app
            .router
            .clone()
            .oneshot(multipart_upload(
                "/api/books/upload",
                file_name,
                &payload,
                true,
            ))
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{file_name}"
        );
        let body = http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes();
        let message = String::from_utf8(body.to_vec()).unwrap();
        assert!(!message.contains(&library_root), "{message}");
        assert!(
            !message.contains("/tmp") && !message.contains(".pdf"),
            "{message}"
        );
    }
    assert!(entries_under(&app.dir.path().join("tmp")).is_empty());
}
