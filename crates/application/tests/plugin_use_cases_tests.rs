use application::plugins::PluginRegistry;
use application::use_cases::{GetPluginConfigUseCase, ListPluginsUseCase, SavePluginConfigUseCase};
use async_trait::async_trait;
use domain::{
    DomainError, Plugin, PluginConfig, PluginConfigField, PluginConfigRepository,
    PluginConfigSchema, PluginMetadata,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct DummyTestPlugin;

impl Plugin for DummyTestPlugin {
    fn id(&self) -> &'static str {
        "test_plugin"
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            id: "test_plugin".to_string(),
            name: "Test Plugin".to_string(),
            version: "1.0.0".to_string(),
            description: "A test plugin for validation".to_string(),
            author: "Tester".to_string(),
        }
    }

    fn config_schema(&self) -> PluginConfigSchema {
        PluginConfigSchema::new()
            .add_field(PluginConfigField::text("api_url", "API URL", "Target URL", true).unwrap())
            .add_field(
                PluginConfigField::secret("api_key", "API Key", "Secret Token", true).unwrap(),
            )
    }

    fn validate_config(&self, config: &PluginConfig) -> Result<(), DomainError> {
        let url = config
            .get_string("api_url")
            .ok_or_else(|| DomainError::ValidationError("api_url is required".to_string()))?;
        if !url.starts_with("http") {
            return Err(DomainError::ValidationError(
                "api_url must start with http".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct InMemoryPluginConfigRepo {
    store: Mutex<HashMap<String, (bool, PluginConfig)>>,
}

#[async_trait]
impl PluginConfigRepository for InMemoryPluginConfigRepo {
    async fn get_config(
        &self,
        plugin_id: &str,
    ) -> Result<Option<(bool, PluginConfig)>, DomainError> {
        let lock = self.store.lock().unwrap();
        Ok(lock.get(plugin_id).cloned())
    }

    async fn save_config(
        &self,
        plugin_id: &str,
        enabled: bool,
        config: &PluginConfig,
    ) -> Result<(), DomainError> {
        let mut lock = self.store.lock().unwrap();
        lock.insert(plugin_id.to_string(), (enabled, config.clone()));
        Ok(())
    }

    async fn delete_config(&self, plugin_id: &str) -> Result<(), DomainError> {
        let mut lock = self.store.lock().unwrap();
        lock.remove(plugin_id);
        Ok(())
    }
}

#[tokio::test]
async fn test_plugin_use_cases_lifecycle() {
    let registry = PluginRegistry::new();
    registry.register(Arc::new(DummyTestPlugin)).unwrap();
    let registry = Arc::new(registry);
    let repo = Arc::new(InMemoryPluginConfigRepo::default());

    let list_use_case = ListPluginsUseCase::new(registry.clone(), repo.clone());
    let get_use_case = GetPluginConfigUseCase::new(registry.clone(), repo.clone());
    let save_use_case = SavePluginConfigUseCase::new(registry.clone(), repo.clone());

    let initial_list = list_use_case.execute().await.unwrap();
    assert_eq!(initial_list.len(), 1);
    assert_eq!(initial_list[0].metadata.id, "test_plugin");
    assert!(!initial_list[0].is_configured);

    let mut invalid_values = HashMap::new();
    invalid_values.insert("api_url".to_string(), serde_json::json!("invalid_url"));
    let err = save_use_case
        .execute("test_plugin", true, PluginConfig::new(invalid_values))
        .await;
    assert!(err.is_err());

    let mut valid_values = HashMap::new();
    valid_values.insert(
        "api_url".to_string(),
        serde_json::json!("https://api.example.com"),
    );
    valid_values.insert("api_key".to_string(), serde_json::json!("super_secret_123"));
    save_use_case
        .execute("test_plugin", true, PluginConfig::new(valid_values))
        .await
        .unwrap();

    let updated_list = list_use_case.execute().await.unwrap();
    assert!(updated_list[0].is_configured);
    assert!(updated_list[0].enabled);

    let masked_detail = get_use_case.execute("test_plugin", true).await.unwrap();
    assert_eq!(
        masked_detail.config.get_string("api_url"),
        Some("https://api.example.com".to_string())
    );
    assert_eq!(
        masked_detail.config.get_secret("api_key"),
        Some("******".to_string())
    );

    let unmasked_detail = get_use_case.execute("test_plugin", false).await.unwrap();
    assert_eq!(
        unmasked_detail.config.get_secret("api_key"),
        Some("super_secret_123".to_string())
    );

    let mut update_values = HashMap::new();
    update_values.insert(
        "api_url".to_string(),
        serde_json::json!("https://api2.example.com"),
    );
    update_values.insert("api_key".to_string(), serde_json::json!("******"));
    save_use_case
        .execute("test_plugin", true, PluginConfig::new(update_values))
        .await
        .unwrap();

    let preserved_detail = get_use_case.execute("test_plugin", false).await.unwrap();
    assert_eq!(
        preserved_detail.config.get_string("api_url"),
        Some("https://api2.example.com".to_string())
    );
    assert_eq!(
        preserved_detail.config.get_secret("api_key"),
        Some("super_secret_123".to_string())
    );
}

struct MockInstalledPlugin {
    id: String,
}

impl Plugin for MockInstalledPlugin {
    fn id(&self) -> &str {
        &self.id
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            id: self.id.clone(),
            name: "Mock Installed".to_string(),
            version: "2.0.0".to_string(),
            description: "Installed dynamically".to_string(),
            author: "Tester".to_string(),
        }
    }

    fn config_schema(&self) -> PluginConfigSchema {
        PluginConfigSchema::new()
    }

    fn validate_config(&self, _config: &PluginConfig) -> Result<(), DomainError> {
        Ok(())
    }
}

#[async_trait]
impl domain::BookPreprocessorPlugin for MockInstalledPlugin {
    fn can_handle(&self, _format: domain::BookFormat, _header_sample: &[u8]) -> bool {
        true
    }

    async fn process(
        &self,
        _format: domain::BookFormat,
        _input_path: &std::path::Path,
        _output_path: &std::path::Path,
        _config: &PluginConfig,
    ) -> Result<domain::BookPreprocessorResult, DomainError> {
        Ok(domain::BookPreprocessorResult::Untouched)
    }
}

struct MockPluginInstaller {
    installed_id: Mutex<Option<String>>,
}

#[async_trait]
impl domain::PluginInstaller for MockPluginInstaller {
    async fn install_from_archive(
        &self,
        archive_bytes: Vec<u8>,
    ) -> Result<Arc<dyn domain::BookPreprocessorPlugin>, DomainError> {
        if archive_bytes.is_empty() {
            return Err(DomainError::ValidationError("Empty archive".to_string()));
        }
        let id = "custom_dynamic".to_string();
        *self.installed_id.lock().unwrap() = Some(id.clone());
        Ok(Arc::new(MockInstalledPlugin { id }))
    }

    async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), DomainError> {
        let mut lock = self.installed_id.lock().unwrap();
        if lock.as_deref() == Some(plugin_id) {
            *lock = None;
            Ok(())
        } else {
            Err(DomainError::NotFound(format!(
                "Plugin {plugin_id} not found"
            )))
        }
    }
}

#[tokio::test]
async fn test_install_and_delete_plugin_use_cases() {
    let registry = Arc::new(PluginRegistry::new());
    let repo = Arc::new(InMemoryPluginConfigRepo::default());
    let installer = Arc::new(MockPluginInstaller {
        installed_id: Mutex::new(None),
    });

    let install_use_case =
        application::use_cases::InstallPluginUseCase::new(registry.clone(), installer.clone());
    let delete_use_case = application::use_cases::DeletePluginUseCase::new(
        registry.clone(),
        repo.clone(),
        installer.clone(),
    );
    let list_use_case = ListPluginsUseCase::new(registry.clone(), repo.clone());

    let empty_err = install_use_case.execute(Vec::new()).await;
    assert!(empty_err.is_err());

    let installed_meta = install_use_case
        .execute(b"valid_zip_payload".to_vec())
        .await
        .unwrap();
    assert_eq!(installed_meta.id, "custom_dynamic");
    assert_eq!(registry.list().unwrap().len(), 1);
    assert_eq!(registry.preprocessors().unwrap().len(), 1);

    let list = list_use_case.execute().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].metadata.id, "custom_dynamic");

    delete_use_case.execute("custom_dynamic").await.unwrap();
    assert_eq!(registry.list().unwrap().len(), 0);
    assert_eq!(registry.preprocessors().unwrap().len(), 0);

    let list_after = list_use_case.execute().await.unwrap();
    assert_eq!(list_after.len(), 0);
}

struct PanickingIdPlugin;

impl Plugin for PanickingIdPlugin {
    fn id(&self) -> &str {
        panic!("plugin id lookup failed")
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            id: "panicking".to_string(),
            name: "Panicking".to_string(),
            version: "1.0.0".to_string(),
            description: "Panics when asked for its id".to_string(),
            author: "Tester".to_string(),
        }
    }

    fn config_schema(&self) -> PluginConfigSchema {
        PluginConfigSchema::new()
    }

    fn validate_config(&self, _config: &PluginConfig) -> Result<(), DomainError> {
        Ok(())
    }
}

#[async_trait]
impl domain::BookPreprocessorPlugin for PanickingIdPlugin {
    fn can_handle(&self, _format: domain::BookFormat, _header_sample: &[u8]) -> bool {
        true
    }

    async fn process(
        &self,
        _format: domain::BookFormat,
        _input_path: &std::path::Path,
        _output_path: &std::path::Path,
        _config: &PluginConfig,
    ) -> Result<domain::BookPreprocessorResult, DomainError> {
        Ok(domain::BookPreprocessorResult::Untouched)
    }
}

fn registry_poisoned_by_a_panicking_preprocessor() -> PluginRegistry {
    let registry = PluginRegistry::new();
    registry
        .register_preprocessor(Arc::new(MockInstalledPlugin {
            id: "kept".to_string(),
        }))
        .unwrap();
    let poisoning = registry.clone();
    let registration =
        std::thread::spawn(move || poisoning.register_preprocessor(Arc::new(PanickingIdPlugin)));
    assert!(registration.join().is_err());
    registry
}

#[test]
fn a_poisoned_registry_reports_an_error_instead_of_an_empty_plugin_list() {
    let registry = registry_poisoned_by_a_panicking_preprocessor();

    assert!(matches!(
        registry.preprocessors(),
        Err(DomainError::Internal(_))
    ));
    assert!(matches!(
        registry.register_preprocessor(Arc::new(MockInstalledPlugin {
            id: "later".to_string()
        })),
        Err(DomainError::Internal(_))
    ));
}

#[test]
fn a_registry_poisoned_while_listing_plugins_fails_every_lookup() {
    let registry = PluginRegistry::new();
    registry.register(Arc::new(DummyTestPlugin)).unwrap();
    let poisoning = registry.clone();
    let registration = std::thread::spawn(move || poisoning.register(Arc::new(PanickingIdPlugin)));
    assert!(registration.join().is_err());

    assert!(matches!(registry.list(), Err(DomainError::Internal(_))));
    assert!(matches!(
        registry.get("test_plugin"),
        Err(DomainError::Internal(_))
    ));
    assert!(matches!(
        registry.unregister("test_plugin"),
        Err(DomainError::Internal(_))
    ));
}

#[tokio::test]
async fn listing_plugins_from_a_poisoned_registry_fails_instead_of_showing_none() {
    let registry = PluginRegistry::new();
    registry.register(Arc::new(DummyTestPlugin)).unwrap();
    let poisoning = registry.clone();
    assert!(
        std::thread::spawn(move || poisoning.register(Arc::new(PanickingIdPlugin)))
            .join()
            .is_err()
    );
    let list_use_case = ListPluginsUseCase::new(
        Arc::new(registry),
        Arc::new(InMemoryPluginConfigRepo::default()),
    );

    assert!(matches!(
        list_use_case.execute().await,
        Err(DomainError::Internal(_))
    ));
}
