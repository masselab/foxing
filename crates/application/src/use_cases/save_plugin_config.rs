use crate::plugins::PluginRegistry;
use domain::{DomainError, PluginConfig, PluginConfigFieldType, PluginConfigRepository};
use std::sync::Arc;

pub struct SavePluginConfigUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
}

impl SavePluginConfigUseCase {
    pub fn new(registry: Arc<PluginRegistry>, repo: Arc<dyn PluginConfigRepository>) -> Self {
        Self { registry, repo }
    }

    pub async fn execute(
        &self,
        plugin_id: &str,
        enabled: bool,
        mut new_config: PluginConfig,
    ) -> Result<(), DomainError> {
        let plugin = self
            .registry
            .get(plugin_id)?
            .ok_or_else(|| DomainError::NotFound(format!("Plugin '{plugin_id}' not found")))?;

        let existing = self.repo.get_config(plugin_id).await?;
        if let Some((_, old_config)) = existing {
            let schema = plugin.config_schema();
            for field in schema.fields {
                if field.field_type == PluginConfigFieldType::Secret {
                    if let Some(new_val) = new_config.values.get(&field.name) {
                        if new_val == "******" {
                            if let Some(old_val) = old_config.values.get(&field.name) {
                                new_config
                                    .values
                                    .insert(field.name.clone(), old_val.clone());
                            }
                        }
                    }
                }
            }
        }

        plugin.validate_config(&new_config)?;
        self.repo
            .save_config(plugin_id, enabled, &new_config)
            .await?;

        Ok(())
    }
}
