use domain::{BookPreprocessorPlugin, DomainError, Plugin};
use std::sync::{Arc, PoisonError, RwLock};

#[derive(Clone, Default)]
pub struct PluginRegistry {
    plugins: Arc<RwLock<Vec<Arc<dyn Plugin>>>>,
    preprocessors: Arc<RwLock<Vec<Arc<dyn BookPreprocessorPlugin>>>>,
}

fn poisoned_registry<Guard>(_: PoisonError<Guard>) -> DomainError {
    DomainError::Internal(
        "The plugin registry is unusable because a plugin panicked while it was being updated"
            .to_string(),
    )
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, plugin: Arc<dyn Plugin>) -> Result<(), DomainError> {
        let mut plugins = self.plugins.write().map_err(poisoned_registry)?;
        plugins.retain(|p| p.id() != plugin.id());
        plugins.push(plugin);
        Ok(())
    }

    pub fn register_preprocessor(
        &self,
        preprocessor: Arc<dyn BookPreprocessorPlugin>,
    ) -> Result<(), DomainError> {
        {
            let mut preprocessors = self.preprocessors.write().map_err(poisoned_registry)?;
            preprocessors.retain(|p| p.id() != preprocessor.id());
            preprocessors.push(preprocessor.clone());
        }
        self.register(preprocessor)
    }

    pub fn unregister(&self, id: &str) -> Result<bool, DomainError> {
        let removed = {
            let mut plugins = self.plugins.write().map_err(poisoned_registry)?;
            let initial_len = plugins.len();
            plugins.retain(|p| p.id() != id);
            plugins.len() < initial_len
        };
        self.preprocessors
            .write()
            .map_err(poisoned_registry)?
            .retain(|p| p.id() != id);
        Ok(removed)
    }

    pub fn get(&self, id: &str) -> Result<Option<Arc<dyn Plugin>>, DomainError> {
        let plugins = self.plugins.read().map_err(poisoned_registry)?;
        Ok(plugins.iter().find(|p| p.id() == id).cloned())
    }

    pub fn list(&self) -> Result<Vec<Arc<dyn Plugin>>, DomainError> {
        Ok(self.plugins.read().map_err(poisoned_registry)?.clone())
    }

    pub fn preprocessors(&self) -> Result<Vec<Arc<dyn BookPreprocessorPlugin>>, DomainError> {
        Ok(self
            .preprocessors
            .read()
            .map_err(poisoned_registry)?
            .clone())
    }
}
