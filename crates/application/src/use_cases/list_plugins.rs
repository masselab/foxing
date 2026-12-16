use super::get_plugin_config::mask_secrets;
use crate::plugins::PluginRegistry;
use domain::{
    DomainError, PluginConfig, PluginConfigRepository, PluginConfigSchema, PluginMetadata,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSummary {
    pub metadata: PluginMetadata,
    pub enabled: bool,
    pub schema: PluginConfigSchema,
    pub is_configured: bool,
    pub config: PluginConfig,
}

pub struct ListPluginsUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
}

impl ListPluginsUseCase {
    pub fn new(registry: Arc<PluginRegistry>, repo: Arc<dyn PluginConfigRepository>) -> Self {
        Self { registry, repo }
    }

    pub async fn execute(&self) -> Result<Vec<PluginSummary>, DomainError> {
        let mut summaries = Vec::new();
        for plugin in self.registry.list()? {
            let id = plugin.id();
            let stored = self.repo.get_config(id).await?;
            let (enabled, mut config) = stored.unwrap_or_else(|| (true, PluginConfig::default()));
            let schema = plugin.config_schema();
            mask_secrets(&schema, &mut config);

            summaries.push(PluginSummary {
                metadata: plugin.metadata(),
                enabled,
                is_configured: !config.values.is_empty(),
                schema,
                config,
            });
        }
        Ok(summaries)
    }
}
