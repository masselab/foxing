use super::{
    author_of_book, begin_write_transaction, remove_author_without_books, repository_error,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    Book, BookFormat, BookPage, BookRepository, BookSortOrder, BookSummary, DomainError,
    PageAnchor, PageRequest,
};
use sqlx::{AssertSqlSafe, Row, SqlitePool};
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
        let sql = format!(
            "{} {} GROUP BY b.id ORDER BY {}",
            summary_select(),
            filter.where_sql(),
            CatalogSortKey::of(sort).order_sql(ScanDirection::Forward)
        );
        let rows = filter
            .bind_all(sqlx::query(AssertSqlSafe(sql)))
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
            .bind_all(sqlx::query(AssertSqlSafe(count_sql)))
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?
            .get("total");
        let total = u64::try_from(total)
            .map_err(|_| DomainError::RepositoryError("Negative book count".to_string()))?;

        let items = match page.anchor() {
            None => self.positional_page(&filter, sort, page, total).await?,
            Some(anchor) => {
                self.anchored_page(&filter, sort, page, anchor, total)
                    .await?
            }
        };

        Ok(BookPage {
            items,
            total,
            page: page.page(),
            per_page: page.per_page(),
        })
    }

    async fn find_summary_by_file_id(
        &self,
        file_id: Uuid,
    ) -> Result<Option<BookSummary>, DomainError> {
        let sql = format!(
            "{} WHERE b.id = (SELECT book_id FROM book_files WHERE id = ?) GROUP BY b.id",
            summary_select()
        );
        let rows = sqlx::query(AssertSqlSafe(sql))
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

impl SqliteBookRepository {
    async fn positional_page(
        &self,
        filter: &CatalogFilter,
        sort: BookSortOrder,
        page: PageRequest,
        total: u64,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let start = page.offset();
        if start >= total {
            return Ok(Vec::new());
        }
        let end = total.min(start + u64::from(page.per_page()));
        let (direction, skipped) = if total - end < start {
            (ScanDirection::Backward, total - end)
        } else {
            (ScanDirection::Forward, start)
        };
        let sql = catalog_page_sql(sort, filter, PageWindow::Offset(direction));
        let rows = filter
            .bind_all(sqlx::query(AssertSqlSafe(sql)))
            .bind(sql_count(end - start)?)
            .bind(sql_count(skipped)?)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        map_summary_rows(rows)
    }

    async fn anchored_page(
        &self,
        filter: &CatalogFilter,
        sort: BookSortOrder,
        page: PageRequest,
        anchor: PageAnchor,
        total: u64,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let (anchor_id, direction) = match anchor {
            PageAnchor::After(id) => (id, ScanDirection::Forward),
            PageAnchor::Before(id) => (id, ScanDirection::Backward),
        };
        let key = CatalogSortKey::of(sort);
        let anchor_key = self.anchor_key(&key, anchor_id).await?;
        let books_past = self
            .books_past(filter, sort, direction, &anchor_key)
            .await?;
        if let Some(corrected) = corrected_anchored_page(direction, books_past, total, page)? {
            return Err(DomainError::MisplacedPageAnchor { page: corrected });
        }
        let sql = catalog_page_sql(sort, filter, PageWindow::Seek(direction));
        let mut statement = filter
            .bind_all(sqlx::query(AssertSqlSafe(sql)))
            .bind(&anchor_key[0]);
        for value in &anchor_key {
            statement = statement.bind(value);
        }
        let rows = statement
            .bind(i64::from(page.per_page()))
            .bind(0_i64)
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        if rows.is_empty() && total > 0 {
            return Err(DomainError::NotFound(format!(
                "No books lie past the page anchor '{anchor_id}'"
            )));
        }
        map_summary_rows(rows)
    }

    async fn books_past(
        &self,
        filter: &CatalogFilter,
        sort: BookSortOrder,
        direction: ScanDirection,
        anchor_key: &[String],
    ) -> Result<u64, DomainError> {
        let sql = catalog_seek_count_sql(sort, filter, direction);
        let mut statement = filter
            .bind_all(sqlx::query(AssertSqlSafe(sql)))
            .bind(&anchor_key[0]);
        for value in anchor_key {
            statement = statement.bind(value);
        }
        let count: i64 = statement
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?
            .get(0);
        u64::try_from(count)
            .map_err(|_| DomainError::RepositoryError("Negative book count".to_string()))
    }

    async fn anchor_key(
        &self,
        key: &CatalogSortKey,
        anchor_id: Uuid,
    ) -> Result<Vec<String>, DomainError> {
        let sql = format!(
            "SELECT {} FROM books b JOIN authors a ON b.author_id = a.id WHERE b.id = ?",
            key.stored_columns.join(", ")
        );
        let row = sqlx::query(AssertSqlSafe(sql))
            .bind(anchor_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?
            .ok_or_else(|| {
                DomainError::NotFound(format!(
                    "The page anchor book '{anchor_id}' no longer exists"
                ))
            })?;
        Ok((0..key.stored_columns.len())
            .map(|index| row.get(index))
            .collect())
    }
}

fn page_of_position(position: u64, per_page: u64) -> u64 {
    position / per_page + 1
}

fn corrected_anchored_page(
    direction: ScanDirection,
    books_past: u64,
    total: u64,
    page: PageRequest,
) -> Result<Option<u32>, DomainError> {
    let per_page = u64::from(page.per_page());
    let requested = u64::from(page.page());
    let corrected = match direction {
        ScanDirection::Forward => {
            let books_through_anchor = total.saturating_sub(books_past);
            let anchor_page = books_through_anchor
                .checked_sub(1)
                .map(|anchor| page_of_position(anchor, per_page));
            let first_shown_page = page_of_position(books_through_anchor, per_page);
            let tolerated = anchor_page == Some(requested - 1) || first_shown_page == requested;
            (!tolerated).then_some(first_shown_page)
        }
        ScanDirection::Backward => {
            let anchor_page = page_of_position(books_past, per_page);
            let last_shown_page = books_past
                .checked_sub(1)
                .map(|last| page_of_position(last, per_page));
            let tolerated = anchor_page == requested + 1 || last_shown_page == Some(requested);
            (!tolerated).then_some((books_past / per_page).max(1))
        }
    };
    corrected
        .map(|corrected| {
            u32::try_from(corrected)
                .map_err(|_| DomainError::ValidationError("Page number is too large".to_string()))
        })
        .transpose()
}

fn sql_count(count: u64) -> Result<i64, DomainError> {
    i64::try_from(count)
        .map_err(|_| DomainError::ValidationError("Page offset is too large".to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanDirection {
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageWindow {
    Offset(ScanDirection),
    Seek(ScanDirection),
}

struct CatalogSortKey {
    walked_tables: &'static str,
    ordered_columns: &'static [&'static str],
    stored_columns: &'static [&'static str],
    descending: bool,
}

impl CatalogSortKey {
    fn of(sort: BookSortOrder) -> Self {
        const TITLE: &[&str] = &["b.title COLLATE NOCASE", "b.id"];
        const TITLE_STORED: &[&str] = &["b.title", "b.id"];
        const BOOKS_FIRST: &str = "books b CROSS JOIN authors a ON b.author_id = a.id";
        match sort {
            BookSortOrder::Recent => Self {
                walked_tables: BOOKS_FIRST,
                ordered_columns: &["b.created_at", "b.id"],
                stored_columns: &["b.created_at", "b.id"],
                descending: true,
            },
            BookSortOrder::TitleAsc => Self {
                walked_tables: BOOKS_FIRST,
                ordered_columns: TITLE,
                stored_columns: TITLE_STORED,
                descending: false,
            },
            BookSortOrder::TitleDesc => Self {
                walked_tables: BOOKS_FIRST,
                ordered_columns: TITLE,
                stored_columns: TITLE_STORED,
                descending: true,
            },
            BookSortOrder::AuthorAsc => Self {
                walked_tables: "authors a CROSS JOIN books b ON b.author_id = a.id",
                ordered_columns: &["a.name COLLATE NOCASE", "a.id", "b.id"],
                stored_columns: &["a.name", "a.id", "b.id"],
                descending: false,
            },
        }
    }

    fn scans_descending(&self, direction: ScanDirection) -> bool {
        self.descending == (direction == ScanDirection::Forward)
    }

    fn order_sql(&self, direction: ScanDirection) -> String {
        let keyword = if self.scans_descending(direction) {
            "DESC"
        } else {
            "ASC"
        };
        self.ordered_columns
            .iter()
            .map(|column| format!("{column} {keyword}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn seek_sql(&self, direction: ScanDirection) -> String {
        let (bound, strict) = if self.scans_descending(direction) {
            ("<=", "<")
        } else {
            (">=", ">")
        };
        let placeholders = vec!["?"; self.ordered_columns.len()].join(", ");
        format!(
            "{} {bound} ? AND ({}) {strict} ({placeholders})",
            self.ordered_columns[0],
            self.ordered_columns.join(", ")
        )
    }
}

pub fn catalog_page_query(
    sort: BookSortOrder,
    query: Option<&str>,
    format: Option<BookFormat>,
    window: PageWindow,
) -> String {
    catalog_page_sql(sort, &CatalogFilter::new(query, format), window)
}

pub fn catalog_seek_count_query(
    sort: BookSortOrder,
    query: Option<&str>,
    format: Option<BookFormat>,
    direction: ScanDirection,
) -> String {
    catalog_seek_count_sql(sort, &CatalogFilter::new(query, format), direction)
}

fn catalog_where_sql(filter: &CatalogFilter, seek: Option<String>) -> String {
    let conditions: Vec<String> = filter
        .clauses
        .iter()
        .map(|clause| clause.to_string())
        .chain(seek)
        .collect();
    if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    }
}

fn catalog_seek_count_sql(
    sort: BookSortOrder,
    filter: &CatalogFilter,
    direction: ScanDirection,
) -> String {
    let key = CatalogSortKey::of(sort);
    format!(
        "SELECT COUNT(*) FROM {} {}",
        key.walked_tables,
        catalog_where_sql(filter, Some(key.seek_sql(direction)))
    )
}

fn catalog_page_sql(sort: BookSortOrder, filter: &CatalogFilter, window: PageWindow) -> String {
    let key = CatalogSortKey::of(sort);
    let (direction, seek) = match window {
        PageWindow::Offset(direction) => (direction, None),
        PageWindow::Seek(direction) => (direction, Some(key.seek_sql(direction))),
    };
    let where_sql = catalog_where_sql(filter, seek);
    format!(
        "WITH page AS MATERIALIZED (SELECT b.id AS id FROM {} {where_sql} ORDER BY {} LIMIT ? OFFSET ?) \
         {SUMMARY_COLUMNS} FROM page p CROSS JOIN books b ON b.id = p.id {SUMMARY_JOINS} GROUP BY b.id ORDER BY {}",
        key.walked_tables,
        key.order_sql(direction),
        key.order_sql(ScanDirection::Forward)
    )
}

const SUMMARY_COLUMNS: &str = "SELECT \
        b.id AS book_id, \
        b.title AS book_title, \
        b.description AS book_description, \
        b.cover_path AS book_cover_path, \
        b.created_at AS book_created_at, \
        a.name AS author_name, \
        COALESCE(GROUP_CONCAT(f.format, ','), '') AS formats_concat, \
        COALESCE(GROUP_CONCAT(f.id, ','), '') AS file_ids_concat";

const SUMMARY_JOINS: &str =
    "JOIN authors a ON b.author_id = a.id LEFT JOIN book_files f ON b.id = f.book_id";

fn summary_select() -> String {
    format!("{SUMMARY_COLUMNS} FROM books b {SUMMARY_JOINS}")
}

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
        mut query: sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments>,
    ) -> sqlx::query::Query<'q, sqlx::Sqlite, sqlx::sqlite::SqliteArguments> {
        for binding in &self.bindings {
            query = query.bind(binding);
        }
        query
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
            let fid = Uuid::parse_str(fid_str).map_err(|e| {
                DomainError::RepositoryError(format!("Invalid file UUID in group_concat: {e}"))
            })?;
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
