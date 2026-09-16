use domain::{BookPreprocessorPlugin, Plugin};
use std::sync::{Arc, RwLock};

#[derive(Clone, Default)]
pub struct PluginRegistry {
    plugins: Arc<RwLock<Vec<Arc<dyn Plugin>>>>,
    preprocessors: Arc<RwLock<Vec<Arc<dyn BookPreprocessorPlugin>>>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self {
            plugins: Arc::new(RwLock::new(Vec::new())),
            preprocessors: Arc::new(RwLock::new(Vec::new())),
        }
    }

    pub fn register(&self, plugin: Arc<dyn Plugin>) {
        if let Ok(mut plugins) = self.plugins.write() {
            plugins.retain(|p| p.id() != plugin.id());
            plugins.push(plugin);
        }
    }

    pub fn register_preprocessor(&self, preprocessor: Arc<dyn BookPreprocessorPlugin>) {
        if let Ok(mut preprocessors) = self.preprocessors.write() {
            preprocessors.retain(|p| p.id() != preprocessor.id());
            preprocessors.push(preprocessor.clone());
        }
        self.register(preprocessor);
    }

    pub fn unregister(&self, id: &str) -> bool {
        let mut removed = false;
        if let Ok(mut plugins) = self.plugins.write() {
            let initial_len = plugins.len();
            plugins.retain(|p| p.id() != id);
            if plugins.len() < initial_len {
                removed = true;
            }
        }
        if let Ok(mut preprocessors) = self.preprocessors.write() {
            preprocessors.retain(|p| p.id() != id);
        }
        removed
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Plugin>> {
        let plugins = self.plugins.read().ok()?;
        plugins.iter().find(|p| p.id() == id).cloned()
    }

    pub fn list(&self) -> Vec<Arc<dyn Plugin>> {
        self.plugins
            .read()
            .map(|p| p.clone())
            .unwrap_or_default()
    }

    pub fn preprocessors(&self) -> Vec<Arc<dyn BookPreprocessorPlugin>> {
        self.preprocessors
            .read()
            .map(|p| p.clone())
            .unwrap_or_default()
    }
}
