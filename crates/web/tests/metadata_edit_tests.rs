mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::DomainError;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

async fn author_count(app: &TestApp, name: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM authors WHERE name = ?")
        .bind(name)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn book_id_of(app: &TestApp, file_id: uuid::Uuid) -> uuid::Uuid {
    let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    uuid::Uuid::parse_str(&book_id).unwrap()
}

#[tokio::test]
async fn rejected_title_creates_no_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            "   ".to_string(),
            "Brand New Author".to_string(),
            None,
        )
        .await;

    assert!(
        matches!(outcome, Err(DomainError::InvalidInput(_))),
        "{outcome:?}"
    );
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn failed_book_update_rolls_back_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;
    sqlx::query("CREATE TRIGGER refuse_book_updates BEFORE UPDATE ON books BEGIN SELECT RAISE(ABORT, 'refused'); END;")
        .execute(&app.pool)
        .await
        .unwrap();

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            "Renamed".to_string(),
            "Brand New Author".to_string(),
            None,
        )
        .await;

    assert!(outcome.is_err());
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn accepted_edit_moves_the_book_to_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    let revised = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            " Renamed ".to_string(),
            "Brand New Author".to_string(),
            Some("About".to_string()),
        )
        .await
        .unwrap();

    assert_eq!(revised.title, "Renamed");
    let (title, author): (String, String) = sqlx::query_as(
        "SELECT b.title, a.name FROM books b JOIN authors a ON a.id = b.author_id WHERE b.id = ?",
    )
    .bind(book_id.to_string())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        (title.as_str(), author.as_str()),
        ("Renamed", "Brand New Author")
    );
}

async fn edit_author_through_the_api(
    app: &TestApp,
    book_id: uuid::Uuid,
    title: &str,
    author_name: &str,
) {
    let payload =
        serde_json::json!({ "title": title, "author_name": author_name, "description": null });
    let status = app
        .router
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
        .status();
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn moving_the_only_book_of_an_author_removes_that_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Lonely",
            "Single Book Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    edit_author_through_the_api(&app, book_id, "Lonely", "Adopting Author").await;

    assert_eq!(author_count(&app, "Single Book Author").await, 0);
    assert_eq!(author_count(&app, "Adopting Author").await, 1);
}

#[tokio::test]
async fn moving_one_of_several_books_keeps_the_author() {
    let app = TestApp::builder().file_database().build().await;
    let first = upload_epub(
        &app,
        minimal_epub(
            "First",
            "Prolific Author",
            "<html><body><p>one</p></body></html>",
        ),
    )
    .await;
    upload_epub(
        &app,
        minimal_epub(
            "Second",
            "Prolific Author",
            "<html><body><p>two</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, first).await;

    edit_author_through_the_api(&app, book_id, "First", "Adopting Author").await;

    assert_eq!(author_count(&app, "Prolific Author").await, 1);
}
