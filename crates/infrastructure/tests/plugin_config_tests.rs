use domain::{PluginConfig, PluginConfigRepository};
use infrastructure::sqlite::{init_sqlite_pool, SqlitePluginConfigRepository};
use std::collections::HashMap;
use tempfile::NamedTempFile;

#[tokio::test]
async fn test_sqlite_plugin_config_lifecycle() {
    let temp_db = NamedTempFile::new().unwrap();
    let db_url = format!("sqlite://{}", temp_db.path().display());
    let pool = init_sqlite_pool(&db_url).await.unwrap();
    let repo = SqlitePluginConfigRepository::new(pool);

    let initial = repo.get_config("builtin").await.unwrap();
    assert!(initial.is_none());

    let mut values = HashMap::new();
    values.insert("auto_decrypt".to_string(), serde_json::json!(true));
    values.insert("kindle_serials".to_string(), serde_json::json!(["B001122334455667"]));
    let config = PluginConfig::new(values);

    repo.save_config("builtin", true, &config).await.unwrap();

    let loaded = repo.get_config("builtin").await.unwrap();
    assert!(loaded.is_some());
    let (enabled, loaded_config) = loaded.unwrap();
    assert!(enabled);
    assert_eq!(loaded_config.get_bool("auto_decrypt"), Some(true));
    assert_eq!(
        loaded_config.get_string_list("kindle_serials"),
        Some(vec!["B001122334455667".to_string()])
    );

    let mut updated_values = HashMap::new();
    updated_values.insert("auto_decrypt".to_string(), serde_json::json!(false));
    let updated_config = PluginConfig::new(updated_values);
    repo.save_config("builtin", false, &updated_config).await.unwrap();

    let reloaded = repo.get_config("builtin").await.unwrap();
    assert!(reloaded.is_some());
    let (enabled_updated, reloaded_config) = reloaded.unwrap();
    assert!(!enabled_updated);
    assert_eq!(reloaded_config.get_bool("auto_decrypt"), Some(false));

    repo.delete_config("builtin").await.unwrap();
    let deleted = repo.get_config("builtin").await.unwrap();
    assert!(deleted.is_none());
}
