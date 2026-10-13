use crate::plugins::PluginRegistry;
use domain::{DomainError, PluginInstaller, PluginMetadata};
use std::sync::Arc;

pub struct InstallPluginUseCase {
    registry: Arc<PluginRegistry>,
    installer: Arc<dyn PluginInstaller>,
}

impl InstallPluginUseCase {
    pub fn new(registry: Arc<PluginRegistry>, installer: Arc<dyn PluginInstaller>) -> Self {
        Self {
            registry,
            installer,
        }
    }

    pub async fn execute(&self, archive_bytes: Vec<u8>) -> Result<PluginMetadata, DomainError> {
        let plugin = self.installer.install_from_archive(archive_bytes).await?;
        let metadata = plugin.metadata();
        self.registry.register_preprocessor(plugin)?;
        Ok(metadata)
    }
}
