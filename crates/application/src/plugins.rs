use domain::{BookPreprocessorPlugin, Plugin};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct PluginRegistry {
    plugins: Vec<Arc<dyn Plugin>>,
    preprocessors: Vec<Arc<dyn BookPreprocessorPlugin>>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, plugin: Arc<dyn Plugin>) {
        self.plugins.push(plugin);
    }

    pub fn register_preprocessor(&mut self, preprocessor: Arc<dyn BookPreprocessorPlugin>) {
        self.preprocessors.push(preprocessor.clone());
        self.plugins.push(preprocessor);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Plugin>> {
        self.plugins.iter().find(|p| p.id() == id).cloned()
    }

    pub fn list(&self) -> &[Arc<dyn Plugin>] {
        &self.plugins
    }

    pub fn preprocessors(&self) -> &[Arc<dyn BookPreprocessorPlugin>] {
        &self.preprocessors
    }
}
