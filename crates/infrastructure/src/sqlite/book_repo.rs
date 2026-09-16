use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{Book, BookFormat, BookRepository, BookSortOrder, BookSummary, DomainError};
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

            Book::new(title, author_id, description, cover_path)
                .map(|mut b| {
                    b.id = id;
                    b.created_at = created_at;
                    b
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
        let mut where_clauses = Vec::new();
        let mut bindings: Vec<String> = Vec::new();

        if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
            where_clauses.push("(b.title LIKE ? OR a.name LIKE ?)");
            let pattern = format!("%{}%", q.trim());
            bindings.push(pattern.clone());
            bindings.push(pattern);
        }

        if let Some(fmt) = format {
            where_clauses.push(
                "EXISTS (SELECT 1 FROM book_files bf WHERE bf.book_id = b.id AND bf.format = ?)",
            );
            bindings.push(fmt.extension().to_string());
        }

        let where_sql = if where_clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_clauses.join(" AND "))
        };

        let order_sql = match sort {
            BookSortOrder::Recent => "b.created_at DESC",
            BookSortOrder::TitleAsc => "b.title COLLATE NOCASE ASC",
            BookSortOrder::TitleDesc => "b.title COLLATE NOCASE DESC",
            BookSortOrder::AuthorAsc => "a.name COLLATE NOCASE ASC",
        };

        let sql = format!(
            r#"
            SELECT 
                b.id as book_id,
                b.title as book_title,
                b.description as book_description,
                b.cover_path as book_cover_path,
                b.created_at as book_created_at,
                a.name as author_name,
                COALESCE(GROUP_CONCAT(f.format, ','), '') as formats_concat,
                COALESCE(GROUP_CONCAT(f.id, ','), '') as file_ids_concat
            FROM books b
            JOIN authors a ON b.author_id = a.id
            LEFT JOIN book_files f ON b.id = f.book_id
            {where_sql}
            GROUP BY b.id
            ORDER BY {order_sql}
            "#
        );

        let mut query_builder = sqlx::query(&sql);
        for bind in &bindings {
            query_builder = query_builder.bind(bind);
        }

        let rows = query_builder
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        map_summary_rows(rows)
    }

    async fn update(&self, book: &Book) -> Result<(), DomainError> {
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
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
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

            Book::new(title, author_id, description, cover_path).map(|mut b| {
                b.id = id;
                b.created_at = created_at;
                b
            })
        })
        .transpose()
    }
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
