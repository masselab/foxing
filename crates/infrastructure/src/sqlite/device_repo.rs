use super::repository_error;
use async_trait::async_trait;
use chrono::DateTime;
use domain::{Device, DeviceKind, DeviceRepository, DomainError, EmailAddress};
use sqlx::{Row, SqlitePool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteDeviceRepository {
    pool: SqlitePool,
}

impl SqliteDeviceRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DeviceRepository for SqliteDeviceRepository {
    async fn list_all(&self) -> Result<Vec<Device>, DomainError> {
        let rows =
            sqlx::query("SELECT id, name, email, kind, created_at FROM devices ORDER BY name ASC")
                .fetch_all(&self.pool)
                .await
                .map_err(repository_error)?;

        let mut devices = Vec::with_capacity(rows.len());
        for r in rows {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let name: String = r.try_get("name").map_err(repository_error)?;
            let email: String = r.try_get("email").map_err(repository_error)?;
            let kind_str: String = r.try_get("kind").map_err(repository_error)?;
            let kind = DeviceKind::parse(&kind_str)
                .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            let created_at = DateTime::from_str(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?;

            devices.push(Device {
                id,
                name,
                email: EmailAddress::parse(&email)?,
                kind,
                created_at,
            });
        }

        Ok(devices)
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Device>, DomainError> {
        let row = sqlx::query("SELECT id, name, email, kind, created_at FROM devices WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?;

        if let Some(r) = row {
            let id_str: String = r.try_get("id").map_err(repository_error)?;
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let name: String = r.try_get("name").map_err(repository_error)?;
            let email: String = r.try_get("email").map_err(repository_error)?;
            let kind_str: String = r.try_get("kind").map_err(repository_error)?;
            let kind = DeviceKind::parse(&kind_str)
                .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
            let created_at_str: String = r.try_get("created_at").map_err(repository_error)?;
            let created_at = DateTime::from_str(&created_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?;

            Ok(Some(Device {
                id,
                name,
                email: EmailAddress::parse(&email)?,
                kind,
                created_at,
            }))
        } else {
            Ok(None)
        }
    }

    async fn insert(&self, device: &Device) -> Result<(), DomainError> {
        let id_str = device.id.to_string();
        let kind_str = device.kind.as_str();
        let created_at_str = device.created_at.to_rfc3339();

        sqlx::query(
            "INSERT INTO devices (id, name, email, kind, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id_str)
        .bind(&device.name)
        .bind(device.email.as_str())
        .bind(kind_str)
        .bind(created_at_str)
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;

        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<bool, DomainError> {
        let result = sqlx::query("DELETE FROM devices WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;

        Ok(result.rows_affected() > 0)
    }
}
