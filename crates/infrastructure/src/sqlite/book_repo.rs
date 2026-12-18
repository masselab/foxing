use super::catalog_links::{
    book_links, insert_book, publication_from_row, remove_unlinked, series_from_json,
    tags_from_json, write_book_details,
};
use super::{begin_write_transaction, contributors_from_json, parse_uuid, repository_error};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    Book, BookFilter, BookFormat, BookPage, BookRepository, BookSortOrder, BookSummary,
    DomainError, PageAnchor, PageRequest,
};
use sqlx::{AssertSqlSafe, Row, SqlitePool};
use uuid::Uuid;

macro_rules! linked_columns {
    () => {
        "(SELECT json_group_array(json_array(a.id, a.name, COALESCE(a.sort_name, a.name), bc.role) ORDER BY bc.position) \
         FROM book_contributors bc JOIN authors a ON a.id = bc.author_id WHERE bc.book_id = b.id) AS contributors_json, \
         (SELECT json_array(s.id, s.name, s.sort_name, b.series_index) FROM series s WHERE s.id = b.series_id) AS series_json, \
         (SELECT json_group_array(json_array(t.id, t.name) ORDER BY t.name COLLATE NOCASE) \
         FROM book_tags bt JOIN tags t ON t.id = bt.tag_id WHERE bt.book_id = b.id) AS tags_json, \
         (SELECT p.name FROM publishers p WHERE p.id = b.publisher_id) AS publisher_name, \
         b.published AS published, \
         (SELECT json_group_array(bl.lang_code ORDER BY bl.position) \
         FROM book_languages bl WHERE bl.book_id = b.id) AS languages_json, \
         (SELECT json_group_array(json_array(bi.scheme, bi.value) ORDER BY bi.scheme) \
         FROM book_identifiers bi WHERE bi.book_id = b.id) AS identifiers_json"
    };
}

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
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        insert_book(&mut transaction, book).await?;
        transaction.commit().await.map_err(repository_error)
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Book>, DomainError> {
        let sql = format!("{BOOK_SELECT} WHERE b.id = ?");
        let row = sqlx::query(AssertSqlSafe(sql))
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?;
        row.map(book_from_row).transpose()
    }

    async fn list_summaries(&self) -> Result<Vec<BookSummary>, DomainError> {
        self.search_with_filter(&BookFilter::default(), BookSortOrder::Recent)
            .await
    }

    async fn search(&self, query: &str) -> Result<Vec<BookSummary>, DomainError> {
        self.search_with_filter(&BookFilter::text(Some(query)), BookSortOrder::TitleAsc)
            .await
    }

    async fn search_with_filter(
        &self,
        filter: &BookFilter,
        sort: BookSortOrder,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let filter = CatalogFilter::new(filter);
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
            .map_err(repository_error)?;
        map_summary_rows(rows)
    }

    async fn search_page(
        &self,
        filter: &BookFilter,
        sort: BookSortOrder,
        page: PageRequest,
    ) -> Result<BookPage, DomainError> {
        let filter = CatalogFilter::new(filter);
        let count_sql = format!(
            "SELECT COUNT(*) AS total FROM books b {}",
            filter.where_sql()
        );
        let total: i64 = filter
            .bind_all(sqlx::query(AssertSqlSafe(count_sql)))
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?
            .try_get("total")
            .map_err(repository_error)?;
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
            .map_err(repository_error)?;
        Ok(map_summary_rows(rows)?.into_iter().next())
    }

    async fn update(&self, book: &Book) -> Result<(), DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let previous_links = book_links(&mut transaction, book.id).await?;
        write_book_details(&mut transaction, book).await?;
        remove_unlinked(&mut transaction, &previous_links).await?;
        transaction.commit().await.map_err(repository_error)
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let links = book_links(&mut transaction, id).await?;
        sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(id.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
        remove_unlinked(&mut transaction, &links).await?;
        transaction.commit().await.map_err(repository_error)
    }

    async fn find_by_title_and_byline(
        &self,
        title: &str,
        byline: &str,
    ) -> Result<Option<Book>, DomainError> {
        let sql = format!("{BOOK_SELECT} WHERE b.title = ? COLLATE NOCASE");
        let rows = sqlx::query(AssertSqlSafe(sql))
            .bind(title.trim())
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        let wanted = byline.trim().to_lowercase();
        for row in rows {
            let book = book_from_row(row)?;
            if book.byline().to_lowercase() == wanted {
                return Ok(Some(book));
            }
        }
        Ok(None)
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
            .try_get(0)
            .map_err(repository_error)?;
        u64::try_from(count)
            .map_err(|_| DomainError::RepositoryError("Negative book count".to_string()))
    }

    async fn anchor_key(
        &self,
        key: &CatalogSortKey,
        anchor_id: Uuid,
    ) -> Result<Vec<String>, DomainError> {
        let sql = format!(
            "SELECT {} FROM books b WHERE b.id = ?",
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
        (0..key.stored_columns.len())
            .map(|index| row.try_get(index).map_err(repository_error))
            .collect()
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
        const TITLE: &[&str] = &["b.title_sort COLLATE NOCASE", "b.id"];
        const TITLE_STORED: &[&str] = &["b.title_sort", "b.id"];
        const BOOKS_FIRST: &str = "books b";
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
                walked_tables: BOOKS_FIRST,
                ordered_columns: &["b.author_sort COLLATE NOCASE", "b.id"],
                stored_columns: &["b.author_sort", "b.id"],
                descending: false,
            },
            BookSortOrder::SeriesIndex => Self {
                walked_tables: BOOKS_FIRST,
                ordered_columns: &["b.series_index", "b.id"],
                stored_columns: &["CAST(b.series_index AS TEXT)", "b.id"],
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

pub fn catalog_page_query(sort: BookSortOrder, filter: &BookFilter, window: PageWindow) -> String {
    catalog_page_sql(sort, &CatalogFilter::new(filter), window)
}

pub fn catalog_seek_count_query(
    sort: BookSortOrder,
    filter: &BookFilter,
    direction: ScanDirection,
) -> String {
    catalog_seek_count_sql(sort, &CatalogFilter::new(filter), direction)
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

const SUMMARY_COLUMNS: &str = concat!(
    "SELECT \
        b.id AS book_id, \
        b.title AS book_title, \
        b.description AS book_description, \
        b.cover_path AS book_cover_path, \
        b.created_at AS book_created_at, \
        ",
    linked_columns!(),
    ", \
        COALESCE(GROUP_CONCAT(f.format, ','), '') AS formats_concat, \
        COALESCE(GROUP_CONCAT(f.id, ','), '') AS file_ids_concat"
);

const SUMMARY_JOINS: &str = "LEFT JOIN book_files f ON b.id = f.book_id";

fn summary_select() -> String {
    format!("{SUMMARY_COLUMNS} FROM books b {SUMMARY_JOINS}")
}

const SEARCH_CLAUSE: &str = "(b.title LIKE ? ESCAPE '\\' \
     OR EXISTS (SELECT 1 FROM book_contributors sc JOIN authors sa ON sa.id = sc.author_id WHERE sc.book_id = b.id AND sa.name LIKE ? ESCAPE '\\') \
     OR EXISTS (SELECT 1 FROM series ss WHERE ss.id = b.series_id AND ss.name LIKE ? ESCAPE '\\') \
     OR EXISTS (SELECT 1 FROM book_tags st JOIN tags sg ON sg.id = st.tag_id WHERE st.book_id = b.id AND sg.name LIKE ? ESCAPE '\\'))";

pub const AUTHOR_FILTER_CLAUSE: &str = "EXISTS (SELECT 1 FROM book_contributors fc WHERE fc.book_id = b.id AND fc.author_id = (SELECT fa.id FROM authors fa WHERE fa.name = ?))";

pub const SERIES_FILTER_CLAUSE: &str =
    "b.series_id = (SELECT fs.id FROM series fs WHERE fs.name = ?)";

pub const LANGUAGE_FILTER_CLAUSE: &str =
    "EXISTS (SELECT 1 FROM book_languages fl WHERE fl.book_id = b.id AND fl.lang_code = ?)";

pub const SHELF_FILTER_CLAUSE: &str =
    "EXISTS (SELECT 1 FROM shelf_books fs WHERE fs.book_id = b.id AND fs.shelf_id = ?)";

pub const PUBLISHER_FILTER_CLAUSE: &str =
    "b.publisher_id = (SELECT fp.id FROM publishers fp WHERE fp.name = ?)";

pub const TAG_FILTER_CLAUSE: &str =
    "EXISTS (SELECT 1 FROM book_tags ft JOIN tags fg ON fg.id = ft.tag_id WHERE ft.book_id = b.id AND fg.name = ?)";

const BOOK_SELECT: &str = concat!(
    "SELECT b.id, b.title, b.title_sort, b.description, b.cover_path, b.created_at, ",
    linked_columns!(),
    " FROM books b"
);

fn book_from_row(row: sqlx::sqlite::SqliteRow) -> Result<Book, DomainError> {
    let created_at: String = row.try_get("created_at").map_err(repository_error)?;
    Ok(Book {
        id: parse_uuid(&row.try_get::<String, _>("id").map_err(repository_error)?)?,
        title: row.try_get("title").map_err(repository_error)?,
        title_sort: row.try_get("title_sort").map_err(repository_error)?,
        contributors: contributors_from_json(
            row.try_get("contributors_json").map_err(repository_error)?,
        )?,
        series: series_from_json(row.try_get("series_json").map_err(repository_error)?)?,
        tags: tags_from_json(row.try_get("tags_json").map_err(repository_error)?)?,
        publication: publication_from_row(&row)?,
        description: row.try_get("description").map_err(repository_error)?,
        cover_path: row.try_get("cover_path").map_err(repository_error)?,
        created_at: DateTime::parse_from_rfc3339(&created_at)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid date: {e}")))?
            .with_timezone(&Utc),
    })
}

pub const FORMAT_FILTER_CLAUSE: &str =
    "EXISTS (SELECT 1 FROM book_files bf WHERE bf.book_id = b.id AND bf.format = ?)";

struct CatalogFilter {
    clauses: Vec<&'static str>,
    bindings: Vec<String>,
}

impl CatalogFilter {
    fn new(filter: &BookFilter) -> Self {
        let mut clauses = Vec::new();
        let mut bindings = Vec::new();
        if let Some(q) = filter
            .text
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
        {
            clauses.push(SEARCH_CLAUSE);
            let pattern = format!("%{}%", escape_like(q));
            bindings.extend(std::iter::repeat_n(
                pattern,
                SEARCH_CLAUSE.matches('?').count(),
            ));
        }
        if let Some(fmt) = filter.format {
            clauses.push(FORMAT_FILTER_CLAUSE);
            bindings.push(fmt.extension().to_string());
        }
        if let Some(language) = filter.language {
            clauses.push(LANGUAGE_FILTER_CLAUSE);
            bindings.push(language.code().to_string());
        }
        if let Some(shelf) = filter.shelf {
            clauses.push(SHELF_FILTER_CLAUSE);
            bindings.push(shelf.to_string());
        }
        let named = [
            (AUTHOR_FILTER_CLAUSE, &filter.author),
            (SERIES_FILTER_CLAUSE, &filter.series),
            (TAG_FILTER_CLAUSE, &filter.tag),
            (PUBLISHER_FILTER_CLAUSE, &filter.publisher),
        ];
        for (clause, name) in named {
            if let Some(name) = name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                clauses.push(clause);
                bindings.push(name.to_string());
            }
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
        let book_id_str: String = r.try_get("book_id").map_err(repository_error)?;
        let id = Uuid::parse_str(&book_id_str)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
        let title: String = r.try_get("book_title").map_err(repository_error)?;
        let contributors =
            contributors_from_json(r.try_get("contributors_json").map_err(repository_error)?)?;
        let series = series_from_json(r.try_get("series_json").map_err(repository_error)?)?;
        let tags = tags_from_json(r.try_get("tags_json").map_err(repository_error)?)?;
        let publication = publication_from_row(&r)?;
        let description: Option<String> =
            r.try_get("book_description").map_err(repository_error)?;
        let cover_path: Option<String> = r.try_get("book_cover_path").map_err(repository_error)?;
        let created_at_str: String = r.try_get("book_created_at").map_err(repository_error)?;
        let created_at = DateTime::parse_from_rfc3339(&created_at_str)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid date: {e}")))?
            .with_timezone(&Utc);

        let formats_concat: String = r.try_get("formats_concat").map_err(repository_error)?;
        let file_ids_concat: String = r.try_get("file_ids_concat").map_err(repository_error)?;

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
            contributors,
            series,
            tags,
            publication,
            description,
            cover_path,
            formats,
            file_ids,
            created_at,
        });
    }

    Ok(summaries)
}
