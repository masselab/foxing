mod support;

use support::{minimal_epub, upload_epub, TestApp};

const MAX_COMPONENT_BYTES: usize = 255;

async fn stored_path(app: &TestApp, file_id: uuid::Uuid) -> String {
    sqlx::query_scalar("SELECT file_path FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn long_titles_upload_with_bounded_path_components() {
    let app = TestApp::new().await;
    let long_ascii = "Long".repeat(75);
    let long_cjk = "長".repeat(90);
    let long_author = "作者".repeat(50);
    assert_eq!(long_ascii.len(), 300);
    assert_eq!(long_cjk.len(), 270);

    for (title, author) in [
        (long_ascii.as_str(), "Long Author"),
        (long_cjk.as_str(), long_author.as_str()),
    ] {
        let file_id = upload_epub(
            &app,
            minimal_epub(title, author, "<html><body><p>x</p></body></html>"),
        )
        .await;
        let path = stored_path(&app, file_id).await;
        for component in path.split('/') {
            assert!(
                component.len() <= MAX_COMPONENT_BYTES,
                "{} bytes in {path}",
                component.len()
            );
        }
        assert!(app.dir.path().join(&path).is_file(), "{path}");
        let stored_title: String = sqlx::query_scalar(
            "SELECT b.title FROM books b JOIN book_files f ON f.book_id = b.id WHERE f.id = ?",
        )
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert_eq!(stored_title, title);
    }
}

#[tokio::test]
async fn tilde_is_not_kept_in_stored_paths() {
    let app = TestApp::new().await;

    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Home ~ Base",
            "Tilde ~ Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;

    let path = stored_path(&app, file_id).await;
    assert!(!path.contains('~'), "{path}");
    assert_eq!(path, "library/Tilde _ Author/Home _ Base/Home _ Base.epub");
}
