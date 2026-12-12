use domain::BookRepository;
use infrastructure::sqlite::{init_sqlite_pool, SqliteBookRepository, MIGRATOR};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::SqlitePool;
use std::str::FromStr;

const LAST_SINGLE_AUTHOR_MIGRATION: i64 = 20261211000001;

#[tokio::test]
async fn single_author_books_keep_their_files_and_gain_a_contributor_row() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("library.db").display()
    );
    let legacy = SqlitePool::connect_with(
        SqliteConnectOptions::from_str(&url)
            .unwrap()
            .foreign_keys(true),
    )
    .await
    .unwrap();
    MIGRATOR
        .run_to(LAST_SINGLE_AUTHOR_MIGRATION, &legacy)
        .await
        .unwrap();
    for statement in [
        "INSERT INTO authors (id, name) VALUES ('00000000-0000-4000-8000-0000000000a1', 'Terry Pratchett')",
        "INSERT INTO authors (id, name) VALUES ('00000000-0000-4000-8000-0000000000a2', 'Homer')",
        "INSERT INTO books (id, title, author_id, created_at) VALUES ('00000000-0000-4000-8000-0000000000b1', 'Mort', '00000000-0000-4000-8000-0000000000a1', '2026-01-01T00:00:00+00:00')",
        "INSERT INTO books (id, title, author_id, created_at) VALUES ('00000000-0000-4000-8000-0000000000b2', 'Odyssey', '00000000-0000-4000-8000-0000000000a2', '2026-01-02T00:00:00+00:00')",
        "INSERT INTO book_files (id, book_id, format, file_path, size_bytes, content_sha256) VALUES ('00000000-0000-4000-8000-0000000000f1', '00000000-0000-4000-8000-0000000000b1', 'epub', 'library/Terry Pratchett/Mort/Mort.epub', 10, 'aa')",
        "INSERT INTO book_files (id, book_id, format, file_path, size_bytes, content_sha256) VALUES ('00000000-0000-4000-8000-0000000000f2', '00000000-0000-4000-8000-0000000000b2', 'pdf', 'library/Homer/Odyssey/Odyssey.pdf', 20, 'bb')",
    ] {
        sqlx::query(statement).execute(&legacy).await.unwrap();
    }
    legacy.close().await;

    let pool = init_sqlite_pool(&url).await.unwrap();

    let files: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, book_id, content_sha256 FROM book_files ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        files,
        [
            (
                "00000000-0000-4000-8000-0000000000f1".to_string(),
                "00000000-0000-4000-8000-0000000000b1".to_string(),
                "aa".to_string()
            ),
            (
                "00000000-0000-4000-8000-0000000000f2".to_string(),
                "00000000-0000-4000-8000-0000000000b2".to_string(),
                "bb".to_string()
            ),
        ]
    );
    let sorts: Vec<(String, String)> =
        sqlx::query_as("SELECT id, author_sort FROM books ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        sorts,
        [
            (
                "00000000-0000-4000-8000-0000000000b1".to_string(),
                "Pratchett, Terry".to_string()
            ),
            (
                "00000000-0000-4000-8000-0000000000b2".to_string(),
                "Homer".to_string()
            ),
        ]
    );
    let violations: Vec<(String,)> =
        sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(violations.is_empty(), "{violations:?}");

    let summaries = SqliteBookRepository::new(pool.clone())
        .list_summaries()
        .await
        .unwrap();
    let mort = summaries.iter().find(|book| book.title == "Mort").unwrap();
    assert_eq!(mort.byline(), "Terry Pratchett");
    assert_eq!(mort.contributors[0].author.sort_name, "Pratchett, Terry");

    sqlx::query("DELETE FROM books WHERE id = '00000000-0000-4000-8000-0000000000b2'")
        .execute(&pool)
        .await
        .unwrap();
    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM book_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 1, "book_files must still cascade from books");
}
