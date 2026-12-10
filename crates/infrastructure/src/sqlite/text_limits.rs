use super::repository_error;
use domain::{
    DomainError, MAX_AUTHOR_BYLINE_CHARS, MAX_BOOK_DESCRIPTION_CHARS, MAX_BOOK_TITLE_CHARS,
};
use sqlx::SqlitePool;

pub struct StoredTextAboveLimit {
    pub field: &'static str,
    pub table: &'static str,
    pub max_chars: usize,
    pub ids: Vec<String>,
}

const STORED_TEXT_FIELDS: [(&str, &str, &str, usize); 3] = [
    (
        "book title",
        "books",
        "SELECT id FROM books WHERE length(title) > ? ORDER BY id",
        MAX_BOOK_TITLE_CHARS,
    ),
    (
        "book description",
        "books",
        "SELECT id FROM books WHERE length(description) > ? ORDER BY id",
        MAX_BOOK_DESCRIPTION_CHARS,
    ),
    (
        "author byline",
        "authors",
        "SELECT id FROM authors WHERE length(name) > ? ORDER BY id",
        MAX_AUTHOR_BYLINE_CHARS,
    ),
];

pub async fn stored_text_above_limits(
    pool: &SqlitePool,
) -> Result<Vec<StoredTextAboveLimit>, DomainError> {
    let mut above_limits = Vec::new();
    for (field, table, query, max_chars) in STORED_TEXT_FIELDS {
        let ids: Vec<String> = sqlx::query_scalar(query)
            .bind(max_chars as i64)
            .fetch_all(pool)
            .await
            .map_err(repository_error)?;
        if !ids.is_empty() {
            above_limits.push(StoredTextAboveLimit {
                field,
                table,
                max_chars,
                ids,
            });
        }
    }
    Ok(above_limits)
}
