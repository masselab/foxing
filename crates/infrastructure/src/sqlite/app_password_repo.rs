use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{AppPassword, AppPasswordRepository, DomainError, KoreaderKeyDigests};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteAppPasswordRepository {
    pool: SqlitePool,
}

impl SqliteAppPasswordRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn database_error(error: sqlx::Error) -> DomainError {
    DomainError::RepositoryError(error.to_string())
}

fn timestamp(seconds: i64) -> Result<DateTime<Utc>, DomainError> {
    DateTime::from_timestamp(seconds, 0)
        .ok_or_else(|| DomainError::RepositoryError(format!("Invalid timestamp: {seconds}")))
}

fn uuid_column(row: &SqliteRow, column: &str) -> Result<Uuid, DomainError> {
    let raw: String = row.get(column);
    Uuid::parse_str(&raw).map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))
}

fn koreader_keys_from(row: &SqliteRow) -> Option<KoreaderKeyDigests> {
    let grouped: Option<String> = row.get("koreader_key_hash");
    let compact: Option<String> = row.get("koreader_compact_key_hash");
    Some(KoreaderKeyDigests {
        grouped: grouped?,
        compact: compact?,
    })
}

const APP_PASSWORD_COLUMNS: &str = "id, user_id, label, token_hash, koreader_key_hash, \
     koreader_compact_key_hash, created_at, last_used_at";

fn app_password_from(row: &SqliteRow) -> Result<AppPassword, DomainError> {
    let last_used_at: Option<i64> = row.get("last_used_at");
    Ok(AppPassword {
        id: uuid_column(row, "id")?,
        user_id: uuid_column(row, "user_id")?,
        label: row.get("label"),
        token_hash: row.get("token_hash"),
        koreader_keys: koreader_keys_from(row),
        created_at: timestamp(row.get("created_at"))?,
        last_used_at: last_used_at.map(timestamp).transpose()?,
    })
}

#[async_trait]
impl AppPasswordRepository for SqliteAppPasswordRepository {
    async fn insert_within_limit(
        &self,
        app_password: &AppPassword,
        limit: u32,
    ) -> Result<bool, DomainError> {
        let result = sqlx::query(
            "INSERT INTO app_passwords (id, user_id, label, token_hash, koreader_key_hash, \
             koreader_compact_key_hash, created_at, last_used_at) \
             SELECT ?, ?, ?, ?, ?, ?, ?, NULL \
             WHERE (SELECT COUNT(*) FROM app_passwords WHERE user_id = ?) < ?",
        )
        .bind(app_password.id.to_string())
        .bind(app_password.user_id.to_string())
        .bind(&app_password.label)
        .bind(&app_password.token_hash)
        .bind(
            app_password
                .koreader_keys
                .as_ref()
                .map(|keys| &keys.grouped),
        )
        .bind(
            app_password
                .koreader_keys
                .as_ref()
                .map(|keys| &keys.compact),
        )
        .bind(app_password.created_at.timestamp())
        .bind(app_password.user_id.to_string())
        .bind(i64::from(limit))
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<AppPassword>, DomainError> {
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {APP_PASSWORD_COLUMNS} \
             FROM app_passwords WHERE user_id = ? ORDER BY created_at, label"
        )))
        .bind(user_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?;
        rows.iter().map(app_password_from).collect()
    }

    async fn find_by_hash(&self, token_hash: &str) -> Result<Option<AppPassword>, DomainError> {
        let row = sqlx::query(AssertSqlSafe(format!(
            "SELECT {APP_PASSWORD_COLUMNS} FROM app_passwords WHERE token_hash = ?"
        )))
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        row.as_ref().map(app_password_from).transpose()
    }

    async fn find_by_koreader_key(
        &self,
        key_hash: &str,
    ) -> Result<Option<AppPassword>, DomainError> {
        let row = sqlx::query(AssertSqlSafe(format!(
            "SELECT {APP_PASSWORD_COLUMNS} FROM app_passwords \
             WHERE koreader_key_hash = ? OR koreader_compact_key_hash = ?"
        )))
        .bind(key_hash)
        .bind(key_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        row.as_ref().map(app_password_from).transpose()
    }

    async fn delete_for_user(&self, user_id: Uuid, id: Uuid) -> Result<bool, DomainError> {
        let result = sqlx::query("DELETE FROM app_passwords WHERE id = ? AND user_id = ?")
            .bind(id.to_string())
            .bind(user_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(database_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn delete_all_for_user(&self, user_id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM app_passwords WHERE user_id = ?")
            .bind(user_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(database_error)?;
        Ok(())
    }

    async fn record_use(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
        unless_used_since: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "UPDATE app_passwords SET last_used_at = ? \
             WHERE id = ? AND (last_used_at IS NULL OR last_used_at < ?)",
        )
        .bind(now.timestamp())
        .bind(id.to_string())
        .bind(unless_used_since.timestamp())
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(())
    }
}
