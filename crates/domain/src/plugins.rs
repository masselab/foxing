use crate::{BookFormat, DomainError};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginConfigFieldType {
    Text,
    Secret,
    File,
    StringList,
    Boolean,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginConfigField {
    pub name: String,
    pub label: String,
    pub description: String,
    pub field_type: PluginConfigFieldType,
    pub required: bool,
    pub default_value: Option<serde_json::Value>,
}

impl PluginConfigField {
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        field_type: PluginConfigFieldType,
        required: bool,
        default_value: Option<serde_json::Value>,
    ) -> Result<Self, DomainError> {
        let name: String = name.into();
        if name.as_str().trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Field name cannot be empty".to_string(),
            ));
        }
        let label: String = label.into();
        if label.as_str().trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Field label cannot be empty".to_string(),
            ));
        }
        Ok(Self {
            name,
            label,
            description: description.into(),
            field_type,
            required,
            default_value,
        })
    }

    pub fn text(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        required: bool,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::Text,
            required,
            None,
        )
    }

    pub fn secret(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        required: bool,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::Secret,
            required,
            None,
        )
    }

    pub fn file(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        required: bool,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::File,
            required,
            None,
        )
    }

    pub fn string_list(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        required: bool,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::StringList,
            required,
            Some(serde_json::json!([])),
        )
    }

    pub fn boolean(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        default_val: bool,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::Boolean,
            false,
            Some(serde_json::json!(default_val)),
        )
    }

    pub fn number(
        name: impl Into<String>,
        label: impl Into<String>,
        description: impl Into<String>,
        required: bool,
        default_val: Option<f64>,
    ) -> Result<Self, DomainError> {
        Self::new(
            name,
            label,
            description,
            PluginConfigFieldType::Number,
            required,
            default_val.map(|v| serde_json::json!(v)),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginConfigSchema {
    pub fields: Vec<PluginConfigField>,
}

impl PluginConfigSchema {
    pub fn new() -> Self {
        Self { fields: Vec::new() }
    }

    pub fn add_field(mut self, field: PluginConfigField) -> Self {
        self.fields.push(field);
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginConfig {
    pub values: HashMap<String, serde_json::Value>,
}

impl PluginConfig {
    pub fn new(values: HashMap<String, serde_json::Value>) -> Self {
        Self { values }
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        self.values
            .get(key)
            .and_then(|v| v.as_str().map(|s| s.to_string()))
    }

    pub fn get_secret(&self, key: &str) -> Option<String> {
        self.get_string(key)
    }

    pub fn get_string_list(&self, key: &str) -> Option<Vec<String>> {
        self.values.get(key).and_then(|v| {
            if let Some(arr) = v.as_array() {
                Some(
                    arr.iter()
                        .filter_map(|item| item.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            } else {
                v.as_str().map(|s| {
                    s.lines()
                        .map(|line| line.trim().to_string())
                        .filter(|line| !line.is_empty())
                        .collect()
                })
            }
        })
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.values.get(key).and_then(|v| v.as_bool())
    }

    pub fn get_number(&self, key: &str) -> Option<f64> {
        self.values.get(key).and_then(|v| v.as_f64())
    }

    pub fn set_value(&mut self, key: impl Into<String>, value: serde_json::Value) {
        self.values.insert(key.into(), value);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
}

pub trait Plugin: Send + Sync {
    fn id(&self) -> &str;
    fn metadata(&self) -> PluginMetadata;
    fn config_schema(&self) -> PluginConfigSchema;
    fn validate_config(&self, config: &PluginConfig) -> Result<(), DomainError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookPreprocessorResult {
    Untouched,
    Processed(PathBuf),
    Converted(PathBuf, BookFormat),
}

#[async_trait]
pub trait BookPreprocessorPlugin: Plugin {
    fn can_handle(&self, format: BookFormat, header_sample: &[u8]) -> bool;
    async fn process(
        &self,
        format: BookFormat,
        input_path: &Path,
        output_path: &Path,
        config: &PluginConfig,
    ) -> Result<BookPreprocessorResult, DomainError>;
}

#[async_trait]
pub trait PluginConfigRepository: Send + Sync {
    async fn get_config(
        &self,
        plugin_id: &str,
    ) -> Result<Option<(bool, PluginConfig)>, DomainError>;
    async fn save_config(
        &self,
        plugin_id: &str,
        enabled: bool,
        config: &PluginConfig,
    ) -> Result<(), DomainError>;
    async fn delete_config(&self, plugin_id: &str) -> Result<(), DomainError>;
}

#[async_trait]
pub trait PluginInstaller: Send + Sync {
    async fn install_from_archive(
        &self,
        archive_bytes: Vec<u8>,
    ) -> Result<Arc<dyn BookPreprocessorPlugin>, DomainError>;
    async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), DomainError>;
}
