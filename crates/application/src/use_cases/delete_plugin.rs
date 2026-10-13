use crate::plugins::PluginRegistry;
use domain::{DomainError, PluginConfigRepository, PluginInstaller};
use std::sync::Arc;

pub struct DeletePluginUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
    installer: Arc<dyn PluginInstaller>,
}

impl DeletePluginUseCase {
    pub fn new(
        registry: Arc<PluginRegistry>,
        repo: Arc<dyn PluginConfigRepository>,
        installer: Arc<dyn PluginInstaller>,
    ) -> Self {
        Self {
            registry,
            repo,
            installer,
        }
    }

    pub async fn execute(&self, plugin_id: &str) -> Result<(), DomainError> {
        if plugin_id == "builtin" {
            return Err(DomainError::ValidationError(
                "Cannot delete built-in system plugin".to_string(),
            ));
        }

        self.installer.uninstall_plugin(plugin_id).await?;
        self.registry.unregister(plugin_id)?;
        self.repo.delete_config(plugin_id).await?;

        Ok(())
    }
}
