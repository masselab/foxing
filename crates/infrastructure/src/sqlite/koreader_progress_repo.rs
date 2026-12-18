use super::repository_error;
use async_trait::async_trait;
use chrono::DateTime;
use domain::{DomainError, KoreaderDocument, KoreaderProgress, KoreaderProgressRepository};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteKoreaderProgressRepository {
    pool: SqlitePool,
}

impl SqliteKoreaderProgressRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn progress_from(
    row: &SqliteRow,
    user_id: Uuid,
    document: &KoreaderDocument,
) -> Result<KoreaderProgress, DomainError> {
    let seconds: i64 = row.try_get("updated_at").map_err(repository_error)?;
    Ok(KoreaderProgress {
        user_id,
        document: document.clone(),
        progress: row.try_get("progress").map_err(repository_error)?,
        percentage: row.try_get("percentage").map_err(repository_error)?,
        device: row.try_get("device").map_err(repository_error)?,
        device_id: row.try_get("device_id").map_err(repository_error)?,
        updated_at: DateTime::from_timestamp(seconds, 0)
            .ok_or_else(|| DomainError::RepositoryError(format!("Invalid timestamp: {seconds}")))?,
    })
}

#[async_trait]
impl KoreaderProgressRepository for SqliteKoreaderProgressRepository {
    async fn save_within_limit(
        &self,
        progress: &KoreaderProgress,
        documents_per_user: u32,
    ) -> Result<bool, DomainError> {
        let user_id = progress.user_id.to_string();
        let result = sqlx::query(
            "INSERT INTO koreader_progress \
             (user_id, document, progress, percentage, device, device_id, updated_at) \
             SELECT ?, ?, ?, ?, ?, ?, ? \
             WHERE EXISTS (SELECT 1 FROM koreader_progress WHERE user_id = ? AND document = ?) \
             OR (SELECT COUNT(*) FROM koreader_progress WHERE user_id = ?) < ? \
             ON CONFLICT (user_id, document) DO UPDATE SET \
             progress = excluded.progress, percentage = excluded.percentage, \
             device = excluded.device, device_id = excluded.device_id, \
             updated_at = excluded.updated_at",
        )
        .bind(&user_id)
        .bind(progress.document.as_str())
        .bind(&progress.progress)
        .bind(progress.percentage)
        .bind(&progress.device)
        .bind(&progress.device_id)
        .bind(progress.updated_at.timestamp())
        .bind(&user_id)
        .bind(progress.document.as_str())
        .bind(&user_id)
        .bind(i64::from(documents_per_user))
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn find(
        &self,
        user_id: Uuid,
        document: &KoreaderDocument,
    ) -> Result<Option<KoreaderProgress>, DomainError> {
        let row = sqlx::query(
            "SELECT progress, percentage, device, device_id, updated_at \
             FROM koreader_progress WHERE user_id = ? AND document = ?",
        )
        .bind(user_id.to_string())
        .bind(document.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?;
        row.map(|row| progress_from(&row, user_id, document))
            .transpose()
    }
}
