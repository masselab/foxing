use super::get_plugin_config::MASKED_SECRET;
use crate::plugins::PluginRegistry;
use crate::SecretInput;
use domain::{
    DomainError, Plugin, PluginConfig, PluginConfigField, PluginConfigFieldType,
    PluginConfigRepository, PluginConfigSchema,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub struct SavePluginConfigUseCase {
    registry: Arc<PluginRegistry>,
    repo: Arc<dyn PluginConfigRepository>,
}

pub fn clear_secret_field_name(field_name: &str) -> String {
    format!("{field_name}__clear")
}

fn number_from_form(field: &PluginConfigField, raw: &str) -> Result<Value, DomainError> {
    raw.parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .map(Value::from)
        .ok_or_else(|| DomainError::ValidationError(format!("{}: enter a number", field.label)))
}

fn secret_from_form(
    field: &PluginConfigField,
    form: &HashMap<String, String>,
    stored: &PluginConfig,
) -> Option<Value> {
    if form.contains_key(&clear_secret_field_name(&field.name)) {
        return None;
    }
    match SecretInput::from_submitted(form.get(&field.name).cloned().unwrap_or_default()) {
        SecretInput::KeepStored => stored.values.get(&field.name).cloned(),
        SecretInput::Replace(secret) => Some(Value::from(secret)),
    }
}

fn config_from_form(
    schema: &PluginConfigSchema,
    form: &HashMap<String, String>,
    stored: &PluginConfig,
) -> Result<PluginConfig, DomainError> {
    let mut config = PluginConfig::default();
    for field in &schema.fields {
        let submitted = form
            .get(&field.name)
            .map(String::as_str)
            .filter(|raw| !raw.trim().is_empty());
        let value = match field.field_type {
            PluginConfigFieldType::Boolean => Some(Value::from(form.contains_key(&field.name))),
            PluginConfigFieldType::Number => submitted
                .map(|raw| number_from_form(field, raw.trim()))
                .transpose()?,
            PluginConfigFieldType::StringList => submitted.map(|raw| {
                Value::from(
                    raw.lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .collect::<Vec<_>>(),
                )
            }),
            PluginConfigFieldType::Text => submitted.map(|raw| Value::from(raw.trim())),
            PluginConfigFieldType::File => {
                submitted.map(|raw| Value::from(raw.replace("\r\n", "\n")))
            }
            PluginConfigFieldType::Secret => secret_from_form(field, form, stored),
        };
        if let Some(value) = value {
            config.set_value(field.name.clone(), value);
        }
    }
    Ok(config)
}

impl SavePluginConfigUseCase {
    pub fn new(registry: Arc<PluginRegistry>, repo: Arc<dyn PluginConfigRepository>) -> Self {
        Self { registry, repo }
    }

    fn plugin(&self, plugin_id: &str) -> Result<Arc<dyn Plugin>, DomainError> {
        self.registry
            .get(plugin_id)?
            .ok_or_else(|| DomainError::NotFound(format!("Plugin '{plugin_id}' not found")))
    }

    async fn stored_config(&self, plugin_id: &str) -> Result<PluginConfig, DomainError> {
        Ok(self
            .repo
            .get_config(plugin_id)
            .await?
            .map(|(_, config)| config)
            .unwrap_or_default())
    }

    async fn persist(
        &self,
        plugin: &dyn Plugin,
        enabled: bool,
        config: PluginConfig,
    ) -> Result<(), DomainError> {
        plugin.validate_config(&config)?;
        self.repo.save_config(plugin.id(), enabled, &config).await
    }

    pub async fn execute(
        &self,
        plugin_id: &str,
        enabled: bool,
        mut new_config: PluginConfig,
    ) -> Result<(), DomainError> {
        let plugin = self.plugin(plugin_id)?;
        let stored = self.stored_config(plugin_id).await?;
        for field in plugin.config_schema().fields {
            if field.field_type != PluginConfigFieldType::Secret {
                continue;
            }
            let masked = new_config
                .values
                .get(&field.name)
                .is_some_and(|value| value == MASKED_SECRET);
            if let (true, Some(old_val)) = (masked, stored.values.get(&field.name)) {
                new_config.set_value(field.name.clone(), old_val.clone());
            }
        }
        self.persist(plugin.as_ref(), enabled, new_config).await
    }

    pub async fn execute_form(
        &self,
        plugin_id: &str,
        enabled: bool,
        form: &HashMap<String, String>,
    ) -> Result<(), DomainError> {
        let plugin = self.plugin(plugin_id)?;
        let stored = self.stored_config(plugin_id).await?;
        let config = config_from_form(&plugin.config_schema(), form, &stored)?;
        self.persist(plugin.as_ref(), enabled, config).await
    }
}
