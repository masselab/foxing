use infrastructure::sqlite::book_repo::FORMAT_FILTER_CLAUSE;
use infrastructure::sqlite::init_sqlite_pool;
use sqlx::Row;

#[tokio::test]
async fn format_filter_looks_up_files_by_book_and_format_together() {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("plan.db").display()
    ))
    .await
    .unwrap();

    let plan = sqlx::query(&format!(
        "EXPLAIN QUERY PLAN SELECT b.id FROM books b WHERE {FORMAT_FILTER_CLAUSE}"
    ))
    .bind("epub")
    .fetch_all(&pool)
    .await
    .unwrap();
    let details: Vec<String> = plan.iter().map(|row| row.get("detail")).collect();

    let file_lookup = details
        .iter()
        .find(|detail| detail.contains(" bf "))
        .unwrap_or_else(|| panic!("no book_files step in plan: {details:?}"));
    assert!(
        file_lookup.contains("idx_book_files_book_id_format (book_id=? AND format=?)"),
        "format filter must probe the composite index per book, plan was {details:?}"
    );
}

#[tokio::test]
async fn format_only_index_is_gone() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'book_files'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert!(indexes.contains(&"idx_book_files_book_id_format".to_string()), "{indexes:?}");
    assert!(!indexes.contains(&"idx_book_files_format".to_string()), "{indexes:?}");
}
