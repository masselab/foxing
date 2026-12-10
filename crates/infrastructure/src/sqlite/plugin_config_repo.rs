use async_trait::async_trait;
use chrono::Utc;
use domain::{DomainError, PluginConfig, PluginConfigRepository};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

#[derive(Clone)]
pub struct SqlitePluginConfigRepository {
    pool: SqlitePool,
}

impl SqlitePluginConfigRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PluginConfigRepository for SqlitePluginConfigRepository {
    async fn get_config(
        &self,
        plugin_id: &str,
    ) -> Result<Option<(bool, PluginConfig)>, DomainError> {
        let row =
            sqlx::query("SELECT enabled, config_json FROM plugin_configs WHERE plugin_id = ?")
                .bind(plugin_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        if let Some(r) = row {
            let enabled_int: i64 = r.get("enabled");
            let enabled = enabled_int != 0;
            let config_json: String = r.get("config_json");
            let values: HashMap<String, serde_json::Value> = serde_json::from_str(&config_json)
                .map_err(|e| {
                    DomainError::RepositoryError(format!("Failed to parse plugin config: {e}"))
                })?;
            Ok(Some((enabled, PluginConfig::new(values))))
        } else {
            Ok(None)
        }
    }

    async fn save_config(
        &self,
        plugin_id: &str,
        enabled: bool,
        config: &PluginConfig,
    ) -> Result<(), DomainError> {
        let config_json = serde_json::to_string(&config.values).map_err(|e| {
            DomainError::RepositoryError(format!("Failed to serialize plugin config: {e}"))
        })?;
        let enabled_int: i64 = if enabled { 1 } else { 0 };
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            "INSERT INTO plugin_configs (plugin_id, enabled, config_json, updated_at) \
             VALUES (?, ?, ?, ?) \
             ON CONFLICT(plugin_id) DO UPDATE SET \
                 enabled = excluded.enabled, \
                 config_json = excluded.config_json, \
                 updated_at = excluded.updated_at",
        )
        .bind(plugin_id)
        .bind(enabled_int)
        .bind(config_json)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
    }

    async fn delete_config(&self, plugin_id: &str) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM plugin_configs WHERE plugin_id = ?")
            .bind(plugin_id)
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
    }
}
