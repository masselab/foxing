use super::{
    author_of_book, begin_write_transaction, remove_author_without_books, repository_error,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    Book, BookFormat, BookPage, BookRepository, BookSortOrder, BookSummary, DomainError, PageRequest,
};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteBookRepository {
    pool: SqlitePool,
}

impl SqliteBookRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BookRepository for SqliteBookRepository {
    async fn insert(&self, book: &Book) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO books (id, title, author_id, description, cover_path, created_at) VALUES (?, ?, ?, ?, ?, ?)"
        )
        .bind(book.id.to_string())
        .bind(&book.title)
        .bind(book.author_id.to_string())
        .bind(&book.description)
        .bind(&book.cover_path)
        .bind(book.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Book>, DomainError> {
        let row = sqlx::query(
            "SELECT id, title, author_id, description, cover_path, created_at FROM books WHERE id = ?"
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        row.map(|r| {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let title: String = r.get("title");
            let author_id_str: String = r.get("author_id");
            let author_id = Uuid::parse_str(&author_id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid author UUID: {e}")))?;
            let description: Option<String> = r.get("description");
            let cover_path: Option<String> = r.get("cover_path");
            let created_at_str: String = r.get("created_at");
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid date: {e}")))?
                .with_timezone(&Utc);

            Ok(Book {
                id,
                title,
                author_id,
                description,
                cover_path,
                created_at,
            })
        })
        .transpose()
    }

    async fn list_summaries(&self) -> Result<Vec<BookSummary>, DomainError> {
        self.search_with_filter(None, None, BookSortOrder::Recent)
            .await
    }

    async fn search(&self, query: &str) -> Result<Vec<BookSummary>, DomainError> {
        self.search_with_filter(Some(query), None, BookSortOrder::TitleAsc)
            .await
    }

    async fn search_with_filter(
        &self,
        query: Option<&str>,
        format: Option<BookFormat>,
        sort: BookSortOrder,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let filter = CatalogFilter::new(query, format);
        let sql = format!("{SUMMARY_SELECT} {} GROUP BY b.id ORDER BY {}", filter.where_sql(), order_sql(sort));
        let rows = filter
            .bind_all(sqlx::query(&sql))
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
        map_summary_rows(rows)
    }

    async fn search_page(
        &self,
        query: Option<&str>,
        format: Option<BookFormat>,
        sort: BookSortOrder,
        page: PageRequest,
    ) -> Result<BookPage, DomainError> {
        let filter = CatalogFilter::new(query, format);
        let count_sql = format!(
            "SELECT COUNT(*) AS total FROM books b JOIN authors a ON b.author_id = a.id {}",
            filter.where_sql()
        );
        let total: i64 = filter
            .bind_all(sqlx::query(&count_sql))
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?
            .get("total");

        let page_sql = format!(
            "{SUMMARY_SELECT} {} GROUP BY b.id ORDER BY {}, b.id LIMIT ? OFFSET ?",
            filter.where_sql(),
            order_sql(sort)
        );
        let offset = i64::try_from(page.offset())
            .map_err(|_| DomainError::ValidationError("Page offset is too large".to_string()))?;
        let rows = filter
            .bind_all(sqlx::query(&page_sql))
            .bind(i64::from(page.per_page()))
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(BookPage {
            items: map_summary_rows(rows)?,
            total: u64::try_from(total)
                .map_err(|_| DomainError::RepositoryError("Negative book count".to_string()))?,
            page: page.page(),
            per_page: page.per_page(),
        })
    }

    async fn find_summary_by_file_id(&self, file_id: Uuid) -> Result<Option<BookSummary>, DomainError> {
        let sql = format!(
            "{SUMMARY_SELECT} WHERE b.id = (SELECT book_id FROM book_files WHERE id = ?) GROUP BY b.id"
        );
        let rows = sqlx::query(&sql)
            .bind(file_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
        Ok(map_summary_rows(rows)?.into_iter().next())
    }

    async fn update(&self, book: &Book) -> Result<(), DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let previous_author_id = author_of_book(&mut transaction, book.id).await?;
        sqlx::query(
            r#"
            UPDATE books
            SET title = ?, author_id = ?, description = ?, cover_path = ?
            WHERE id = ?
            "#,
        )
        .bind(&book.title)
        .bind(book.author_id.to_string())
        .bind(&book.description)
        .bind(&book.cover_path)
        .bind(book.id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(repository_error)?;
        if let Some(author_id) = previous_author_id {
            remove_author_without_books(&mut transaction, &author_id).await?;
        }
        transaction.commit().await.map_err(repository_error)
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let author_id = author_of_book(&mut transaction, id).await?;
        sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(id.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
        if let Some(author_id) = author_id {
            remove_author_without_books(&mut transaction, &author_id).await?;
        }
        transaction.commit().await.map_err(repository_error)
    }

    async fn find_by_title_and_author(
        &self,
        title: &str,
        author_id: Uuid,
    ) -> Result<Option<Book>, DomainError> {
        let row = sqlx::query(
            "SELECT id, title, author_id, description, cover_path, created_at FROM books WHERE LOWER(title) = LOWER(?) AND author_id = ?"
        )
        .bind(title.trim())
        .bind(author_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        row.map(|r| {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let title: String = r.get("title");
            let author_id_str: String = r.get("author_id");
            let author_id = Uuid::parse_str(&author_id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid author UUID: {e}")))?;
            let description: Option<String> = r.get("description");
            let cover_path: Option<String> = r.get("cover_path");
            let created_at_str: String = r.get("created_at");
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid date: {e}")))?
                .with_timezone(&Utc);

            Ok(Book {
                id,
                title,
                author_id,
                description,
                cover_path,
                created_at,
            })
        })
        .transpose()
    }
}

const SUMMARY_SELECT: &str = "SELECT \
        b.id AS book_id, \
        b.title AS book_title, \
        b.description AS book_description, \
        b.cover_path AS book_cover_path, \
        b.created_at AS book_created_at, \
        a.name AS author_name, \
        COALESCE(GROUP_CONCAT(f.format, ','), '') AS formats_concat, \
        COALESCE(GROUP_CONCAT(f.id, ','), '') AS file_ids_concat \
    FROM books b \
    JOIN authors a ON b.author_id = a.id \
    LEFT JOIN book_files f ON b.id = f.book_id";

pub const FORMAT_FILTER_CLAUSE: &str =
    "EXISTS (SELECT 1 FROM book_files bf WHERE bf.book_id = b.id AND bf.format = ?)";

struct CatalogFilter {
    clauses: Vec<&'static str>,
    bindings: Vec<String>,
}

impl CatalogFilter {
    fn new(query: Option<&str>, format: Option<BookFormat>) -> Self {
        let mut clauses = Vec::new();
        let mut bindings = Vec::new();
        if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
            clauses.push("(b.title LIKE ? ESCAPE '\\' OR a.name LIKE ? ESCAPE '\\')");
            let pattern = format!("%{}%", escape_like(q));
            bindings.push(pattern.clone());
            bindings.push(pattern);
        }
        if let Some(fmt) = format {
            clauses.push(FORMAT_FILTER_CLAUSE);
            bindings.push(fmt.extension().to_string());
        }
        Self { clauses, bindings }
    }

    fn where_sql(&self) -> String {
        if self.clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", self.clauses.join(" AND "))
        }
    }

    fn bind_all<'q>(
        &'q self,
        mut query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
    ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments<'q>> {
        for binding in &self.bindings {
            query = query.bind(binding);
        }
        query
    }
}

fn order_sql(sort: BookSortOrder) -> &'static str {
    match sort {
        BookSortOrder::Recent => "b.created_at DESC",
        BookSortOrder::TitleAsc => "b.title COLLATE NOCASE ASC",
        BookSortOrder::TitleDesc => "b.title COLLATE NOCASE DESC",
        BookSortOrder::AuthorAsc => "a.name COLLATE NOCASE ASC",
    }
}

fn escape_like(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn map_summary_rows(rows: Vec<sqlx::sqlite::SqliteRow>) -> Result<Vec<BookSummary>, DomainError> {
    let mut summaries = Vec::with_capacity(rows.len());

    for r in rows {
        let book_id_str: String = r.get("book_id");
        let id = Uuid::parse_str(&book_id_str)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
        let title: String = r.get("book_title");
        let author_name: String = r.get("author_name");
        let description: Option<String> = r.get("book_description");
        let cover_path: Option<String> = r.get("book_cover_path");
        let created_at_str: String = r.get("book_created_at");
        let created_at = DateTime::parse_from_rfc3339(&created_at_str)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid date: {e}")))?
            .with_timezone(&Utc);

        let formats_concat: String = r.get("formats_concat");
        let file_ids_concat: String = r.get("file_ids_concat");

        let mut formats = Vec::new();
        for fmt_str in formats_concat.split(',').filter(|s| !s.is_empty()) {
            let fmt = BookFormat::from_extension(fmt_str)?;
            formats.push(fmt);
        }

        let mut file_ids = Vec::new();
        for fid_str in file_ids_concat.split(',').filter(|s| !s.is_empty()) {
            let fid = Uuid::parse_str(fid_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid file UUID in group_concat: {e}")))?;
            file_ids.push(fid);
        }

        summaries.push(BookSummary {
            id,
            title,
            author_name,
            description,
            cover_path,
            formats,
            file_ids,
            created_at,
        });
    }

    Ok(summaries)
}
