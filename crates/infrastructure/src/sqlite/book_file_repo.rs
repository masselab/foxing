use super::repository_error;
use async_trait::async_trait;
use domain::{
    BookFile, BookFileRepository, BookFormat, ContentDigest, DomainError, FileFingerprint,
};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

pub const FILES_OF_BOOK_QUERY: &str =
    "SELECT id, book_id, format, file_path, size_bytes FROM book_files WHERE book_id = ? ORDER BY format ASC";

#[derive(Clone)]
pub struct SqliteBookFileRepository {
    pool: SqlitePool,
}

impl SqliteBookFileRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BookFileRepository for SqliteBookFileRepository {
    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError> {
        let row = sqlx::query(
            "SELECT id, book_id, format, file_path, size_bytes FROM book_files WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?;

        row.map(|r| {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let book_id_str: String = r.try_get("book_id").map_err(repository_error)?;
            let book_id = Uuid::parse_str(&book_id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid book UUID: {e}")))?;
            let format_str: String = r.try_get("format").map_err(repository_error)?;
            let format = BookFormat::from_extension(&format_str)?;
            let file_path: String = r.try_get("file_path").map_err(repository_error)?;
            let size_bytes: i64 = r.try_get("size_bytes").map_err(repository_error)?;

            if size_bytes <= 0 {
                return Err(DomainError::ValidationError(format!(
                    "Invalid file size {size_bytes} stored for file {id}"
                )));
            }

            Ok(BookFile {
                id,
                book_id,
                format,
                file_path,
                size_bytes: size_bytes as u64,
            })
        })
        .transpose()
    }

    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError> {
        let rows = sqlx::query(FILES_OF_BOOK_QUERY)
            .bind(book_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;

        let mut files = Vec::with_capacity(rows.len());
        for r in rows {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let format_str: String = r.try_get("format").map_err(repository_error)?;
            let format = BookFormat::from_extension(&format_str)?;
            let file_path: String = r.try_get("file_path").map_err(repository_error)?;
            let size_bytes: i64 = r.try_get("size_bytes").map_err(repository_error)?;

            if size_bytes <= 0 {
                return Err(DomainError::ValidationError(format!(
                    "Invalid file size {size_bytes} stored for file {id}"
                )));
            }

            files.push(BookFile {
                id,
                book_id,
                format,
                file_path,
                size_bytes: size_bytes as u64,
            });
        }

        Ok(files)
    }

    async fn find_by_digest(
        &self,
        digest: &ContentDigest,
    ) -> Result<Option<BookFile>, DomainError> {
        let row = sqlx::query("SELECT id FROM book_files WHERE content_sha256 = ?")
            .bind(digest.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?;
        match row {
            Some(r) => {
                let id_str: String = r.try_get("id").map_err(repository_error)?;
                let id = Uuid::parse_str(&id_str)
                    .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
                self.get_by_id(id).await
            }
            None => Ok(None),
        }
    }

    async fn content_digest(&self, id: Uuid) -> Result<Option<ContentDigest>, DomainError> {
        let digest: Option<Option<String>> =
            sqlx::query_scalar("SELECT content_sha256 FROM book_files WHERE id = ?")
                .bind(id.to_string())
                .fetch_optional(&self.pool)
                .await
                .map_err(repository_error)?;
        digest.flatten().map(ContentDigest::from_hex).transpose()
    }

    async fn update_content(&self, id: Uuid, content: &FileFingerprint) -> Result<(), DomainError> {
        if content.size_bytes == 0 {
            return Err(DomainError::ValidationError(
                "File size cannot be zero".to_string(),
            ));
        }
        let size_bytes = i64::try_from(content.size_bytes)
            .map_err(|_| DomainError::ValidationError("Book file is too large".to_string()))?;

        let updated =
            sqlx::query("UPDATE book_files SET size_bytes = ?, content_sha256 = ? WHERE id = ?")
                .bind(size_bytes)
                .bind(content.digest.as_str())
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(repository_error)?;
        if updated.rows_affected() == 0 {
            return Err(DomainError::NotFound(format!(
                "Book file with ID '{id}' not found"
            )));
        }

        Ok(())
    }

    async fn list_without_digest(&self) -> Result<Vec<BookFile>, DomainError> {
        let rows = sqlx::query("SELECT id, book_id, format, file_path, size_bytes FROM book_files WHERE content_sha256 IS NULL ORDER BY file_path ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        rows.iter().map(book_file_from_row).collect()
    }

    async fn record_missing_digest(
        &self,
        id: Uuid,
        digest: &ContentDigest,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "UPDATE book_files SET content_sha256 = ? WHERE id = ? AND content_sha256 IS NULL",
        )
        .bind(digest.as_str())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM book_files WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;

        Ok(())
    }
}

fn book_file_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<BookFile, DomainError> {
    let id_str: String = row.try_get("id").map_err(repository_error)?;
    let id = Uuid::parse_str(&id_str)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
    let book_id_str: String = row.try_get("book_id").map_err(repository_error)?;
    let book_id = Uuid::parse_str(&book_id_str)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid book UUID: {e}")))?;
    let format_str: String = row.try_get("format").map_err(repository_error)?;
    let size_bytes: i64 = row.try_get("size_bytes").map_err(repository_error)?;
    if size_bytes <= 0 {
        return Err(DomainError::ValidationError(format!(
            "Invalid file size {size_bytes} stored for file {id}"
        )));
    }
    Ok(BookFile {
        id,
        book_id,
        format: BookFormat::from_extension(&format_str)?,
        file_path: row.try_get("file_path").map_err(repository_error)?,
        size_bytes: size_bytes as u64,
    })
}
