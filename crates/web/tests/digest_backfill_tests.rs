mod support;

use application::{BackfillContentDigestsUseCase, DigestBackfillReport};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use sha2::{Digest, Sha256};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use uuid::Uuid;

async fn file_row(app: &TestApp, file_id: Uuid) -> (String, String) {
    sqlx::query_as("SELECT book_id, file_path FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn digest_of(app: &TestApp, file_path: &str) -> Option<String> {
    sqlx::query_scalar("SELECT content_sha256 FROM book_files WHERE file_path = ?")
        .bind(file_path)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn insert_legacy_row(app: &TestApp, book_id: &str, file_path: &str) {
    sqlx::query("INSERT INTO book_files (id, book_id, format, file_path, size_bytes, content_sha256) VALUES (?, ?, 'epub', ?, 10, NULL)")
        .bind(Uuid::new_v4().to_string())
        .bind(book_id)
        .bind(file_path)
        .execute(&app.pool)
        .await
        .unwrap();
}

async fn upload_status(app: &TestApp, bytes: Vec<u8>) -> StatusCode {
    let boundary = "backfill-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"again.epub\"\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn legacy_rows_without_digest_are_fingerprinted_once() {
    let app = TestApp::builder().file_database().build().await;
    let legacy_bytes = minimal_epub(
        "Legacy",
        "Old Author",
        "<html><body><p>legacy</p></body></html>",
    );
    let legacy_id = upload_epub(&app, legacy_bytes.clone()).await;
    let (book_id, legacy_path) = file_row(&app, legacy_id).await;
    let copy_path = format!("{legacy_path}.copy.epub");
    std::fs::copy(
        app.dir.path().join(&legacy_path),
        app.dir.path().join(&copy_path),
    )
    .unwrap();
    sqlx::query("UPDATE book_files SET content_sha256 = NULL")
        .execute(&app.pool)
        .await
        .unwrap();
    insert_legacy_row(&app, &book_id, &copy_path).await;
    insert_legacy_row(&app, &book_id, "library/Old Author/Legacy/missing.epub").await;
    assert_eq!(
        upload_status(&app, legacy_bytes.clone()).await,
        StatusCode::CREATED
    );
    sqlx::query("DELETE FROM book_files WHERE content_sha256 IS NOT NULL")
        .execute(&app.pool)
        .await
        .unwrap();

    let use_case = BackfillContentDigestsUseCase::new(
        app.state.file_repo.clone(),
        app.state.file_storage.clone(),
    );
    let report = use_case.execute().await.unwrap();

    assert_eq!(
        report,
        DigestBackfillReport {
            recorded: 1,
            duplicates: 1,
            unreadable: 1
        }
    );
    let expected = format!("{:x}", Sha256::digest(&legacy_bytes));
    let recorded = [
        digest_of(&app, &legacy_path).await,
        digest_of(&app, &copy_path).await,
    ];
    assert_eq!(
        recorded
            .iter()
            .filter(|d| d.as_deref() == Some(expected.as_str()))
            .count(),
        1,
        "{recorded:?}"
    );
    assert_eq!(
        upload_status(&app, legacy_bytes).await,
        StatusCode::CONFLICT
    );

    let second_pass = use_case.execute().await.unwrap();
    assert_eq!(second_pass.recorded, 0);
}
