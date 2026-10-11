mod support;

use domain::DomainError;
use support::{minimal_epub, upload_epub, TestApp};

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
    let file_id = upload_epub(&app, minimal_epub("Original", "Old Author", "<html><body><p>x</p></body></html>")).await;
    let book_id = book_id_of(&app, file_id).await;

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(book_id, "   ".to_string(), "Brand New Author".to_string(), None)
        .await;

    assert!(matches!(outcome, Err(DomainError::ValidationError(_))), "{outcome:?}");
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn failed_book_update_rolls_back_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Original", "Old Author", "<html><body><p>x</p></body></html>")).await;
    let book_id = book_id_of(&app, file_id).await;
    sqlx::query("CREATE TRIGGER refuse_book_updates BEFORE UPDATE ON books BEGIN SELECT RAISE(ABORT, 'refused'); END;")
        .execute(&app.pool)
        .await
        .unwrap();

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(book_id, "Renamed".to_string(), "Brand New Author".to_string(), None)
        .await;

    assert!(outcome.is_err());
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn accepted_edit_moves_the_book_to_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Original", "Old Author", "<html><body><p>x</p></body></html>")).await;
    let book_id = book_id_of(&app, file_id).await;

    let revised = app
        .state
        .update_book_metadata_use_case
        .execute(book_id, " Renamed ".to_string(), "Brand New Author".to_string(), Some("About".to_string()))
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
    assert_eq!((title.as_str(), author.as_str()), ("Renamed", "Brand New Author"));
}
