use super::{parse_uuid, repository_error, timestamp};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{BookReadingStatus, DomainError, ReadingStatus, ReadingStatusRepository};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteReadingStatusRepository {
    pool: SqlitePool,
}

impl SqliteReadingStatusRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReadingStatusRepository for SqliteReadingStatusRepository {
    async fn status(
        &self,
        user_id: Uuid,
        book_id: Uuid,
    ) -> Result<Option<BookReadingStatus>, DomainError> {
        sqlx::query(
            "SELECT user_id, book_id, status, updated_at FROM reading_status WHERE user_id = ? AND book_id = ?",
        )
        .bind(user_id.to_string())
        .bind(book_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .map(|row| {
            Ok(BookReadingStatus {
                user_id: parse_uuid(row.try_get("user_id").map_err(repository_error)?)?,
                book_id: parse_uuid(row.try_get("book_id").map_err(repository_error)?)?,
                status: ReadingStatus::from_code(row.try_get("status").map_err(repository_error)?)?,
                updated_at: timestamp(&row, "updated_at")?,
            })
        })
        .transpose()
    }

    async fn save(&self, status: &BookReadingStatus) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO reading_status (user_id, book_id, status, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (user_id, book_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
        )
        .bind(status.user_id.to_string())
        .bind(status.book_id.to_string())
        .bind(status.status.code())
        .bind(status.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn clear(&self, user_id: Uuid, book_id: Uuid) -> Result<bool, DomainError> {
        let result = sqlx::query("DELETE FROM reading_status WHERE user_id = ? AND book_id = ?")
            .bind(user_id.to_string())
            .bind(book_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn start_reading_file(
        &self,
        user_id: Uuid,
        file_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO reading_status (user_id, book_id, status, updated_at) \
             SELECT ?, book_id, 'reading', ? FROM book_files WHERE id = ? \
             ON CONFLICT (user_id, book_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at \
             WHERE reading_status.status = 'want_to_read'",
        )
        .bind(user_id.to_string())
        .bind(at.to_rfc3339())
        .bind(file_id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }
}
