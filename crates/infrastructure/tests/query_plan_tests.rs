use domain::{BookFilter, BookFormat, BookSortOrder};
use infrastructure::sqlite::book_file_repo::FILES_OF_BOOK_QUERY;
use infrastructure::sqlite::book_repo::{
    catalog_page_query, catalog_seek_count_query, PageWindow, ScanDirection, FORMAT_FILTER_CLAUSE,
};
use infrastructure::sqlite::init_sqlite_pool;
use sqlx::{AssertSqlSafe, Row};

#[tokio::test]
async fn format_filter_looks_up_files_by_book_and_format_together() {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("plan.db").display()
    ))
    .await
    .unwrap();

    let plan = sqlx::query(AssertSqlSafe(format!(
        "EXPLAIN QUERY PLAN SELECT b.id FROM books b WHERE {FORMAT_FILTER_CLAUSE}"
    )))
    .bind("epub")
    .fetch_all(&pool)
    .await
    .unwrap();
    let details: Vec<String> = plan
        .iter()
        .map(|row| row.try_get("detail").unwrap())
        .collect();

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

    assert!(
        indexes.contains(&"idx_book_files_book_id_format".to_string()),
        "{indexes:?}"
    );
    assert!(
        !indexes.contains(&"idx_book_files_format".to_string()),
        "{indexes:?}"
    );
}

#[tokio::test]
async fn files_of_a_book_are_found_through_the_composite_index_alone() {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("plan.db").display()
    ))
    .await
    .unwrap();

    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'book_files'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        !indexes.contains(&"idx_book_files_book_id".to_string()),
        "{indexes:?}"
    );

    let plan = sqlx::query(AssertSqlSafe(format!(
        "EXPLAIN QUERY PLAN {FILES_OF_BOOK_QUERY}"
    )))
    .bind("book")
    .fetch_all(&pool)
    .await
    .unwrap();
    let details: Vec<String> = plan
        .iter()
        .map(|row| row.try_get("detail").unwrap())
        .collect();
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("idx_book_files_book_id_format (book_id=?)")),
        "files of a book must be looked up through the composite index, plan was {details:?}"
    );
    assert!(
        !details
            .iter()
            .any(|detail| detail.contains("SCAN book_files")),
        "files of a book must never scan the table, plan was {details:?}"
    );
}

async fn plan_database() -> (tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("plan.db").display()
    ))
    .await
    .unwrap();
    (dir, pool)
}

struct PagePlan {
    selection: Vec<String>,
    summaries: Vec<String>,
}

async fn page_plan(pool: &sqlx::SqlitePool, sql: &str) -> PagePlan {
    let rows = sqlx::query(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
        .fetch_all(pool)
        .await
        .unwrap();
    let steps: Vec<(i64, i64, String)> = rows
        .iter()
        .map(|row| {
            (
                row.try_get("id").unwrap(),
                row.try_get("parent").unwrap(),
                row.try_get("detail").unwrap(),
            )
        })
        .collect();
    let mut selection: Vec<i64> = steps
        .iter()
        .filter(|(_, _, detail)| detail.starts_with("MATERIALIZE page"))
        .map(|(id, _, _)| *id)
        .collect();
    assert_eq!(
        selection.len(),
        1,
        "the page of ids must be materialized once: {steps:?}"
    );
    let mut details = Vec::new();
    let mut cursor = 0;
    while cursor < selection.len() {
        for (id, parent, detail) in &steps {
            if *parent == selection[cursor] {
                selection.push(*id);
                details.push(detail.clone());
            }
        }
        cursor += 1;
    }
    let summaries = steps
        .iter()
        .filter(|(id, _, _)| !selection.contains(id))
        .map(|(_, _, detail)| detail.clone())
        .collect();
    PagePlan {
        selection: details,
        summaries,
    }
}

fn sort_key_index(sort: BookSortOrder) -> &'static str {
    match sort {
        BookSortOrder::Recent => "idx_books_created_at_id",
        BookSortOrder::TitleAsc | BookSortOrder::TitleDesc => "idx_books_title_sort_nocase_id",
        BookSortOrder::AuthorAsc => "idx_books_author_sort_nocase_id",
        BookSortOrder::SeriesIndex => "idx_books_series_id_index",
    }
}

fn plan_filter(
    text: Option<&str>,
    format: Option<BookFormat>,
    series: Option<&str>,
    tag: Option<&str>,
) -> BookFilter {
    BookFilter {
        text: text.map(str::to_string),
        format,
        series: series.map(str::to_string),
        tag: tag.map(str::to_string),
        ..BookFilter::default()
    }
}

fn filter_for(sort: BookSortOrder) -> BookFilter {
    let series = (sort == BookSortOrder::SeriesIndex).then_some("Saga");
    plan_filter(None, None, series, None)
}

#[tokio::test]
async fn every_catalog_page_walks_its_sort_key_index_without_sorting_the_library() {
    let (_dir, pool) = plan_database().await;
    let sorts = [
        BookSortOrder::Recent,
        BookSortOrder::TitleAsc,
        BookSortOrder::TitleDesc,
        BookSortOrder::AuthorAsc,
        BookSortOrder::SeriesIndex,
    ];
    let directions = [ScanDirection::Forward, ScanDirection::Backward];
    for sort in sorts {
        let series = filter_for(sort).series;
        let filters = [
            plan_filter(None, None, series.as_deref(), None),
            plan_filter(None, Some(BookFormat::Epub), series.as_deref(), None),
            plan_filter(Some("tales"), None, series.as_deref(), None),
            plan_filter(
                Some("tales"),
                Some(BookFormat::Pdf),
                series.as_deref(),
                None,
            ),
            plan_filter(None, None, series.as_deref(), Some("sf")),
        ];
        for filter in &filters {
            for direction in directions {
                for window in [PageWindow::Offset(direction), PageWindow::Seek(direction)] {
                    let sql = catalog_page_query(sort, filter, window);
                    let plan = page_plan(&pool, &sql).await;
                    assert_eq!(
                        plan.summaries.iter().filter(|detail| detail.starts_with("SCAN")).collect::<Vec<_>>(),
                        ["SCAN p"],
                        "{sort:?} {window:?} must load summaries for the page ids only, plan was {:?}",
                        plan.summaries
                    );
                    let details = plan.selection;
                    let index = sort_key_index(sort);
                    let walk = details
                        .iter()
                        .find(|detail| detail.contains(index))
                        .unwrap_or_else(|| {
                            panic!("{sort:?} {window:?} must walk {index}, plan was {details:?}")
                        });
                    if matches!(window, PageWindow::Seek(_)) {
                        assert!(
                            walk.starts_with("SEARCH"),
                            "{sort:?} {window:?} must seek into {index}, plan was {details:?}"
                        );
                    }
                    assert!(
                        !details
                            .iter()
                            .any(|detail| detail == "USE TEMP B-TREE FOR ORDER BY"),
                        "{sort:?} {window:?} must not sort the whole library, plan was {details:?}"
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn counting_the_books_past_an_anchor_seeks_into_its_sort_key_index() {
    let (_dir, pool) = plan_database().await;
    let sorts = [
        BookSortOrder::Recent,
        BookSortOrder::TitleAsc,
        BookSortOrder::TitleDesc,
        BookSortOrder::AuthorAsc,
        BookSortOrder::SeriesIndex,
    ];
    for sort in sorts {
        for direction in [ScanDirection::Forward, ScanDirection::Backward] {
            let sql = catalog_seek_count_query(sort, &filter_for(sort), direction);
            let details: Vec<String> =
                sqlx::query(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                    .fetch_all(&pool)
                    .await
                    .unwrap()
                    .iter()
                    .map(|row| row.try_get("detail").unwrap())
                    .collect();
            let index = sort_key_index(sort);
            assert!(
                details
                    .iter()
                    .any(|detail| detail.starts_with("SEARCH") && detail.contains(index)),
                "{sort:?} {direction:?} must seek into {index}, plan was {details:?}"
            );
        }
    }
}

#[tokio::test]
async fn sort_key_indexes_replace_the_case_sensitive_title_index() {
    let (_dir, pool) = plan_database().await;
    let indexes: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'index'")
            .fetch_all(&pool)
            .await
            .unwrap();
    for wanted in [
        "idx_books_title_sort_nocase_id",
        "idx_books_created_at_id",
        "idx_books_author_sort_nocase_id",
        "idx_book_contributors_author_id",
        "idx_authors_name_nocase_id",
    ] {
        assert!(
            indexes.contains(&wanted.to_string()),
            "{wanted} missing from {indexes:?}"
        );
    }
    for dropped in [
        "idx_books_title",
        "idx_books_author_id",
        "idx_books_author_id_id",
    ] {
        assert!(
            !indexes.contains(&dropped.to_string()),
            "{dropped} still in {indexes:?}"
        );
    }

    let plan = sqlx::query(
        "EXPLAIN QUERY PLAN SELECT b.id FROM books b ORDER BY b.title_sort COLLATE NOCASE, b.id LIMIT 48",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let details: Vec<String> = plan
        .iter()
        .map(|row| row.try_get("detail").unwrap())
        .collect();
    assert!(
        !details.iter().any(|detail| detail.contains("TEMP B-TREE")),
        "the first title page must not sort the library, plan was {details:?}"
    );
}
