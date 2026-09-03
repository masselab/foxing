use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{Book, BookFormat, BookRepository, BookSummary, DomainError};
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
        let sql = r#"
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
            GROUP BY b.id
            ORDER BY b.created_at DESC
        "#;

        let rows = sqlx::query(sql)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        map_summary_rows(rows)
    }

    async fn search(&self, query: &str) -> Result<Vec<BookSummary>, DomainError> {
        let pattern = format!("%{}%", query.trim());
        let sql = r#"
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
            WHERE b.title LIKE ? OR a.name LIKE ?
            GROUP BY b.id
            ORDER BY b.title ASC
        "#;

        let rows = sqlx::query(sql)
            .bind(&pattern)
            .bind(&pattern)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        map_summary_rows(rows)
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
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
