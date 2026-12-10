use crate::plugins::PluginRegistry;
use domain::{DomainError, PluginConfig, PluginConfigFieldType, PluginConfigRepository};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfigDetail {
    pub enabled: bool,
    pub config: PluginConfig,
}

pub struct GetPluginConfigUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
}

impl GetPluginConfigUseCase {
    pub fn new(registry: Arc<PluginRegistry>, repo: Arc<dyn PluginConfigRepository>) -> Self {
        Self { registry, repo }
    }

    pub async fn execute(
        &self,
        plugin_id: &str,
        mask_secrets: bool,
    ) -> Result<PluginConfigDetail, DomainError> {
        let plugin = self
            .registry
            .get(plugin_id)?
            .ok_or_else(|| DomainError::NotFound(format!("Plugin '{plugin_id}' not found")))?;

        let (enabled, mut config) = self
            .repo
            .get_config(plugin_id)
            .await?
            .unwrap_or_else(|| (true, PluginConfig::default()));

        if mask_secrets {
            let schema = plugin.config_schema();
            for field in schema.fields {
                if field.field_type == PluginConfigFieldType::Secret {
                    if let Some(val) = config.values.get_mut(&field.name) {
                        if val.is_string() && !val.as_str().unwrap_or_default().is_empty() {
                            *val = serde_json::json!("******");
                        }
                    }
                }
            }
        }

        Ok(PluginConfigDetail { enabled, config })
    }
}
