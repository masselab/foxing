use domain::{PluginConfig, PluginConfigField, PluginConfigFieldType, PluginConfigSchema};
use std::collections::HashMap;

#[test]
fn test_plugin_config_field_validation() {
    let field = PluginConfigField::text("api_key", "API Key", "Key for API", true);
    assert!(field.is_ok());
    let field = field.unwrap();
    assert_eq!(field.name, "api_key");
    assert_eq!(field.field_type, PluginConfigFieldType::Text);
    assert!(field.required);

    let empty_name = PluginConfigField::text("  ", "Label", "Desc", true);
    assert!(empty_name.is_err());

    let empty_label = PluginConfigField::text("name", "  ", "Desc", true);
    assert!(empty_label.is_err());
}

#[test]
fn test_plugin_config_schema_builder() {
    let schema = PluginConfigSchema::new()
        .add_field(
            PluginConfigField::boolean("auto_run", "Auto Run", "Run automatically", true).unwrap(),
        )
        .add_field(
            PluginConfigField::string_list("serials", "Serials", "Device serials", false).unwrap(),
        );

    assert_eq!(schema.fields.len(), 2);
    assert_eq!(schema.fields[0].name, "auto_run");
    assert_eq!(schema.fields[1].name, "serials");
}

#[test]
fn test_plugin_config_accessors() {
    let mut values = HashMap::new();
    values.insert("username".to_string(), serde_json::json!("john_doe"));
    values.insert("secret_token".to_string(), serde_json::json!("xyz123"));
    values.insert("enabled".to_string(), serde_json::json!(true));
    values.insert("timeout".to_string(), serde_json::json!(42.5));
    values.insert("tags".to_string(), serde_json::json!(["scifi", "fantasy"]));

    let config = PluginConfig::new(values);

    assert_eq!(config.get_string("username"), Some("john_doe".to_string()));
    assert_eq!(
        config.get_secret("secret_token"),
        Some("xyz123".to_string())
    );
    assert_eq!(config.get_bool("enabled"), Some(true));
    assert_eq!(config.get_number("timeout"), Some(42.5));
    assert_eq!(
        config.get_string_list("tags"),
        Some(vec!["scifi".to_string(), "fantasy".to_string()])
    );
    assert_eq!(config.get_string("nonexistent"), None);
}

#[test]
fn test_plugin_config_newline_separated_string_list() {
    let mut values = HashMap::new();
    values.insert(
        "lines".to_string(),
        serde_json::json!("serial1\nserial2\n\nserial3 "),
    );
    let config = PluginConfig::new(values);

    assert_eq!(
        config.get_string_list("lines"),
        Some(vec![
            "serial1".to_string(),
            "serial2".to_string(),
            "serial3".to_string()
        ])
    );
}
