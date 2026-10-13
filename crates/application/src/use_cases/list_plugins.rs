use crate::plugins::PluginRegistry;
use domain::{DomainError, PluginConfigRepository, PluginConfigSchema, PluginMetadata};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSummary {
    pub metadata: PluginMetadata,
    pub enabled: bool,
    pub schema: PluginConfigSchema,
    pub is_configured: bool,
    pub can_delete: bool,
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
            let (enabled, is_configured) = match stored {
                Some((en, cfg)) => (en, !cfg.values.is_empty()),
                None => (true, false),
            };

            let can_delete = id != "builtin";

            summaries.push(PluginSummary {
                metadata: plugin.metadata(),
                enabled,
                schema: plugin.config_schema(),
                is_configured,
                can_delete,
            });
        }
        Ok(summaries)
    }
}
