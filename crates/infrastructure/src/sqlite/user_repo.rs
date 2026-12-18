use super::repository_error;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{DomainError, User, UserRepository, UserRole};
use sqlx::{Row, SqlitePool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteUserRepository {
    pool: SqlitePool,
}

impl SqliteUserRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl UserRepository for SqliteUserRepository {
    async fn save(&self, user: &User) -> Result<(), DomainError> {
        let id_str = user.id.to_string();
        let role_str = user.role.to_string();
        let created_at_str = user.created_at.to_rfc3339();

        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role, created_at) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
                 username = excluded.username, \
                 password_hash = excluded.password_hash, \
                 role = excluded.role",
        )
        .bind(id_str)
        .bind(&user.username)
        .bind(&user.password_hash)
        .bind(role_str)
        .bind(created_at_str)
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;

        Ok(())
    }

    async fn insert_if_no_users(&self, user: &User) -> Result<bool, DomainError> {
        let result = sqlx::query(
            "INSERT INTO users (id, username, password_hash, role, created_at) \
             SELECT ?, ?, ?, ?, ? WHERE NOT EXISTS (SELECT 1 FROM users)",
        )
        .bind(user.id.to_string())
        .bind(&user.username)
        .bind(&user.password_hash)
        .bind(user.role.to_string())
        .bind(user.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<User>, DomainError> {
        let row = sqlx::query(
            "SELECT id, username, password_hash, role, created_at FROM users WHERE id = ?",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?;

        if let Some(r) = row {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let user_id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let username: String = r.try_get("username").map_err(repository_error)?;
            let password_hash: String = r.try_get("password_hash").map_err(repository_error)?;
            let role_str: String = r.try_get("role").map_err(repository_error)?;
            let role = UserRole::from_str(&role_str)?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?
                .with_timezone(&Utc);

            Ok(Some(User {
                id: user_id,
                username,
                password_hash,
                role,
                created_at,
            }))
        } else {
            Ok(None)
        }
    }

    async fn get_by_username(&self, username: &str) -> Result<Option<User>, DomainError> {
        let row = sqlx::query(
            "SELECT id, username, password_hash, role, created_at FROM users WHERE username = ?",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?;

        if let Some(r) = row {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let user_id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let username: String = r.try_get("username").map_err(repository_error)?;
            let password_hash: String = r.try_get("password_hash").map_err(repository_error)?;
            let role_str: String = r.try_get("role").map_err(repository_error)?;
            let role = UserRole::from_str(&role_str)?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?
                .with_timezone(&Utc);

            Ok(Some(User {
                id: user_id,
                username,
                password_hash,
                role,
                created_at,
            }))
        } else {
            Ok(None)
        }
    }

    async fn list_all(&self) -> Result<Vec<User>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, username, password_hash, role, created_at FROM users ORDER BY username ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;

        let mut users = Vec::with_capacity(rows.len());
        for r in rows {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let user_id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let username: String = r.try_get("username").map_err(repository_error)?;
            let password_hash: String = r.try_get("password_hash").map_err(repository_error)?;
            let role_str: String = r.try_get("role").map_err(repository_error)?;
            let role = UserRole::from_str(&role_str)?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?
                .with_timezone(&Utc);

            users.push(User {
                id: user_id,
                username,
                password_hash,
                role,
                created_at,
            });
        }
        Ok(users)
    }

    async fn count(&self) -> Result<usize, DomainError> {
        let row = sqlx::query("SELECT COUNT(*) as count FROM users")
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?;

        let count: i64 = row.try_get("count").map_err(repository_error)?;
        Ok(count as usize)
    }

    async fn update_password_hash(
        &self,
        id: Uuid,
        password_hash: &str,
    ) -> Result<bool, DomainError> {
        let result = sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(password_hash)
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn update_role_keeping_an_admin(
        &self,
        id: Uuid,
        role: UserRole,
    ) -> Result<bool, DomainError> {
        let result = sqlx::query(
            "UPDATE users SET role = ?1 WHERE id = ?2 \
             AND (?1 = 'admin' OR role <> 'admin' \
                  OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
        )
        .bind(role.to_string())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(result.rows_affected() == 1)
    }

    async fn delete_keeping_an_admin(&self, id: Uuid) -> Result<bool, DomainError> {
        let result = sqlx::query(
            "DELETE FROM users WHERE id = ? \
             AND (role <> 'admin' OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
        )
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(result.rows_affected() == 1)
    }
}
