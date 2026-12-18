use super::repository_error;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{DomainError, Session, SessionRepository, User, UserRole};
use sqlx::{Row, SqlitePool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteSessionRepository {
    pool: SqlitePool,
}

impl SqliteSessionRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SessionRepository for SqliteSessionRepository {
    async fn insert(&self, session: &Session) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&session.token_hash)
        .bind(session.user_id.to_string())
        .bind(session.created_at.timestamp())
        .bind(session.expires_at.timestamp())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn find_active_user(
        &self,
        token_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<User>, DomainError> {
        let row = sqlx::query(
            "SELECT u.id, u.username, u.password_hash, u.role, u.created_at \
             FROM sessions s JOIN users u ON u.id = s.user_id \
             WHERE s.token_hash = ? AND s.expires_at > ?",
        )
        .bind(token_hash)
        .bind(now.timestamp())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?;

        row.map(|r| {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let role_str: String = r.try_get("role").map_err(repository_error)?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            Ok(User {
                id: Uuid::parse_str(&id_str)
                    .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?,
                username: r.try_get("username").map_err(repository_error)?,
                password_hash: r.try_get("password_hash").map_err(repository_error)?,
                role: UserRole::from_str(&role_str)?,
                created_at: DateTime::parse_from_rfc3339(&created_at_str)
                    .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?
                    .with_timezone(&Utc),
            })
        })
        .transpose()
    }

    async fn delete(&self, token_hash: &str) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(())
    }

    async fn delete_expired(&self, now: DateTime<Utc>) -> Result<u64, DomainError> {
        let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
            .bind(now.timestamp())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(result.rows_affected())
    }

    async fn delete_for_user(
        &self,
        user_id: Uuid,
        keep_token_hash: Option<&str>,
    ) -> Result<u64, DomainError> {
        let result = sqlx::query(
            "DELETE FROM sessions WHERE user_id = ? AND token_hash IS NOT COALESCE(?, '')",
        )
        .bind(user_id.to_string())
        .bind(keep_token_hash)
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(result.rows_affected())
    }
}
