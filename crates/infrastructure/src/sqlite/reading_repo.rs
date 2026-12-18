use super::{parse_uuid, repository_error, timestamp};
use async_trait::async_trait;
use domain::{Bookmark, ChapterLocator, DomainError, ReadingProgress, ReadingRepository};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteReadingRepository {
    pool: SqlitePool,
}

impl SqliteReadingRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn chapter_column(chapter: u32) -> i64 {
    i64::from(chapter)
}

fn locator_from(chapter: i64, progress: f64) -> Result<ChapterLocator, DomainError> {
    let chapter = u32::try_from(chapter)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid chapter: {e}")))?;
    ChapterLocator::new(chapter, progress)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid stored position: {e}")))
}

fn progress_from(row: &SqliteRow) -> Result<ReadingProgress, DomainError> {
    let chapter: Option<i64> = row.try_get("chapter").map_err(repository_error)?;
    let chapter_progress: Option<f64> =
        row.try_get("chapter_progress").map_err(repository_error)?;
    let locator = match (chapter, chapter_progress) {
        (Some(chapter), Some(progress)) => Some(locator_from(chapter, progress)?),
        _ => None,
    };
    Ok(ReadingProgress {
        user_id: parse_uuid(row.try_get("user_id").map_err(repository_error)?)?,
        file_id: parse_uuid(row.try_get("file_id").map_err(repository_error)?)?,
        percentage: row.try_get("percentage").map_err(repository_error)?,
        locator,
        updated_at: timestamp(row, "updated_at")?,
    })
}

fn bookmark_from(row: &SqliteRow) -> Result<Bookmark, DomainError> {
    Ok(Bookmark {
        id: parse_uuid(row.try_get("id").map_err(repository_error)?)?,
        user_id: parse_uuid(row.try_get("user_id").map_err(repository_error)?)?,
        file_id: parse_uuid(row.try_get("file_id").map_err(repository_error)?)?,
        locator: locator_from(
            row.try_get("chapter").map_err(repository_error)?,
            row.try_get("chapter_progress").map_err(repository_error)?,
        )?,
        label: row.try_get("label").map_err(repository_error)?,
        created_at: timestamp(row, "created_at")?,
    })
}

#[async_trait]
impl ReadingRepository for SqliteReadingRepository {
    async fn progress(
        &self,
        user_id: Uuid,
        file_id: Uuid,
    ) -> Result<Option<ReadingProgress>, DomainError> {
        sqlx::query(
            "SELECT user_id, file_id, percentage, chapter, chapter_progress, updated_at \
             FROM reading_progress WHERE user_id = ? AND file_id = ?",
        )
        .bind(user_id.to_string())
        .bind(file_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .as_ref()
        .map(progress_from)
        .transpose()
    }

    async fn save_progress(&self, progress: &ReadingProgress) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO reading_progress (user_id, file_id, percentage, chapter, chapter_progress, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, file_id) DO UPDATE SET \
             percentage = excluded.percentage, chapter = excluded.chapter, \
             chapter_progress = excluded.chapter_progress, updated_at = excluded.updated_at",
        )
        .bind(progress.user_id.to_string())
        .bind(progress.file_id.to_string())
        .bind(progress.percentage)
        .bind(progress.locator.map(|locator| chapter_column(locator.chapter)))
        .bind(progress.locator.map(|locator| locator.progress))
        .bind(progress.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn bookmarks(&self, user_id: Uuid, file_id: Uuid) -> Result<Vec<Bookmark>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, user_id, file_id, chapter, chapter_progress, label, created_at \
             FROM reading_bookmarks WHERE user_id = ? AND file_id = ? \
             ORDER BY chapter, chapter_progress, created_at, id",
        )
        .bind(user_id.to_string())
        .bind(file_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;
        rows.iter().map(bookmark_from).collect()
    }

    async fn add_bookmark(&self, bookmark: &Bookmark, limit: usize) -> Result<bool, DomainError> {
        let limit = i64::try_from(limit)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid bookmark limit: {e}")))?;
        let inserted = sqlx::query(
            "INSERT INTO reading_bookmarks (id, user_id, file_id, chapter, chapter_progress, label, created_at) \
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7 \
             WHERE (SELECT COUNT(*) FROM reading_bookmarks WHERE user_id = ?2 AND file_id = ?3) < ?8",
        )
        .bind(bookmark.id.to_string())
        .bind(bookmark.user_id.to_string())
        .bind(bookmark.file_id.to_string())
        .bind(chapter_column(bookmark.locator.chapter))
        .bind(bookmark.locator.progress)
        .bind(&bookmark.label)
        .bind(bookmark.created_at.to_rfc3339())
        .bind(limit)
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn delete_bookmark(&self, user_id: Uuid, id: Uuid) -> Result<bool, DomainError> {
        let deleted = sqlx::query("DELETE FROM reading_bookmarks WHERE id = ? AND user_id = ?")
            .bind(id.to_string())
            .bind(user_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(deleted.rows_affected() == 1)
    }
}
