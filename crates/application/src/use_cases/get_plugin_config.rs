use crate::plugins::PluginRegistry;
use domain::{
    DomainError, PluginConfig, PluginConfigFieldType, PluginConfigRepository, PluginConfigSchema,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MASKED_SECRET: &str = "******";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfigDetail {
    pub enabled: bool,
    pub config: PluginConfig,
}

pub struct GetPluginConfigUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
}

pub(crate) fn mask_secrets(schema: &PluginConfigSchema, config: &mut PluginConfig) {
    for field in &schema.fields {
        if field.field_type != PluginConfigFieldType::Secret {
            continue;
        }
        if let Some(val) = config.values.get_mut(&field.name) {
            if val.as_str().is_some_and(|secret| !secret.is_empty()) {
                *val = serde_json::json!(MASKED_SECRET);
            }
        }
    }
}

impl GetPluginConfigUseCase {
    pub fn new(registry: Arc<PluginRegistry>, repo: Arc<dyn PluginConfigRepository>) -> Self {
        Self { registry, repo }
    }

    pub async fn execute(
        &self,
        plugin_id: &str,
        mask: bool,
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

        if mask {
            mask_secrets(&plugin.config_schema(), &mut config);
        }

        Ok(PluginConfigDetail { enabled, config })
    }
}
