use async_trait::async_trait;
use domain::{
    BookFormat, BookPreprocessorPlugin, BookPreprocessorResult, DomainError, Plugin, PluginConfig,
    PluginConfigSchema, PluginMetadata,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

const PLUGIN_SEARCH_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    #[serde(default = "default_plugin_type")]
    pub r#type: String,
    #[serde(default)]
    pub formats: Vec<String>,
    #[serde(default)]
    pub entrypoint: Option<String>,
    #[serde(default)]
    pub config_schema: Option<PluginConfigSchema>,
}

fn default_plugin_type() -> String {
    "preprocessor".to_string()
}

pub struct ExternalPreprocessorPlugin {
    manifest: PluginManifest,
    plugin_dir: PathBuf,
}

impl ExternalPreprocessorPlugin {
    pub fn new(manifest: PluginManifest, plugin_dir: PathBuf) -> Self {
        Self {
            manifest,
            plugin_dir,
        }
    }

    pub fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    pub fn plugin_dir(&self) -> &Path {
        &self.plugin_dir
    }
}

impl Plugin for ExternalPreprocessorPlugin {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            id: self.manifest.id.clone(),
            name: self.manifest.name.clone(),
            version: self.manifest.version.clone(),
            description: self.manifest.description.clone(),
            author: self.manifest.author.clone(),
        }
    }

    fn config_schema(&self) -> PluginConfigSchema {
        self.manifest.config_schema.clone().unwrap_or_default()
    }

    fn validate_config(&self, _config: &PluginConfig) -> Result<(), DomainError> {
        Ok(())
    }
}

#[async_trait]
impl BookPreprocessorPlugin for ExternalPreprocessorPlugin {
    fn can_handle(&self, format: BookFormat, _header_sample: &[u8]) -> bool {
        let fmt_str = match format {
            BookFormat::Epub => "epub",
            BookFormat::Pdf => "pdf",
        };
        if self.manifest.formats.is_empty() {
            true
        } else {
            self.manifest
                .formats
                .iter()
                .any(|f| f.eq_ignore_ascii_case(fmt_str))
        }
    }

    async fn process(
        &self,
        format: BookFormat,
        input_path: &Path,
        output_path: &Path,
        config: &PluginConfig,
    ) -> Result<BookPreprocessorResult, DomainError> {
        let entrypoint = match &self.manifest.entrypoint {
            Some(ep) if !ep.trim().is_empty() => ep,
            _ => return Ok(BookPreprocessorResult::Untouched),
        };

        let executable_path = self.plugin_dir.join(entrypoint);
        if !executable_path.exists() {
            return Err(DomainError::StorageError(format!(
                "Plugin '{}' entrypoint not found at '{}'",
                self.manifest.id,
                executable_path.display()
            )));
        }

        let fmt_str = match format {
            BookFormat::Epub => "epub",
            BookFormat::Pdf => "pdf",
        };

        let config_json = serde_json::to_string(&config.values).unwrap_or_else(|_| "{}".to_string());

        let canonical_executable = std::fs::canonicalize(&executable_path).unwrap_or(executable_path);
        let canonical_input = std::fs::canonicalize(input_path).unwrap_or_else(|_| input_path.to_path_buf());
        let canonical_output = if output_path.is_relative() {
            std::env::current_dir().unwrap_or_default().join(output_path)
        } else {
            output_path.to_path_buf()
        };

        let sandbox_dir = tempfile::tempdir().map_err(|e| {
            DomainError::StorageError(format!("Cannot create plugin sandbox directory: {e}"))
        })?;
        let canonical_plugin_dir =
            std::fs::canonicalize(&self.plugin_dir).unwrap_or_else(|_| self.plugin_dir.clone());

        let mut cmd = Command::new(&canonical_executable);
        cmd.arg(fmt_str)
            .arg(&canonical_input)
            .arg(&canonical_output)
            .current_dir(sandbox_dir.path())
            .env_clear()
            .env("PATH", PLUGIN_SEARCH_PATH)
            .env("HOME", sandbox_dir.path())
            .env("TMPDIR", sandbox_dir.path())
            .env("LANG", "C.UTF-8")
            .env("CALIBRE_PLUGIN_DIR", &canonical_plugin_dir)
            .env("CALIBRE_PLUGIN_FORMAT", fmt_str)
            .env("CALIBRE_PLUGIN_INPUT", &canonical_input)
            .env("CALIBRE_PLUGIN_OUTPUT", &canonical_output)
            .env("CALIBRE_PLUGIN_CONFIG", config_json)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);

        let process_future = cmd.output();
        let output = match timeout(Duration::from_secs(30), process_future).await {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => {
                return Err(DomainError::StorageError(format!(
                    "Failed to execute external plugin '{}': {e}",
                    self.manifest.id
                )))
            }
            Err(_) => {
                return Err(DomainError::StorageError(format!(
                    "External plugin '{}' timed out after 30 seconds",
                    self.manifest.id
                )))
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(DomainError::DrmError(format!(
                "Plugin '{}' failed: {}",
                self.manifest.id,
                stderr.trim()
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("UNTOUCHED") || !output_path.exists() {
            Ok(BookPreprocessorResult::Untouched)
        } else {
            let metadata = fs::metadata(output_path)
                .map_err(|e| DomainError::StorageError(format!("Cannot read plugin output: {e}")))?;
            if metadata.len() == 0 {
                Ok(BookPreprocessorResult::Untouched)
            } else {
                Ok(BookPreprocessorResult::Processed(output_path.to_path_buf()))
            }
        }
    }
}

pub fn discover_external_plugins(
    plugins_dir: &Path,
) -> Result<Vec<Arc<dyn BookPreprocessorPlugin>>, DomainError> {
    if !plugins_dir.exists() {
        fs::create_dir_all(plugins_dir).map_err(|e| {
            DomainError::StorageError(format!(
                "Failed to create plugins directory '{}': {e}",
                plugins_dir.display()
            ))
        })?;
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(plugins_dir).map_err(|e| {
        DomainError::StorageError(format!(
            "Failed to read plugins directory '{}': {e}",
            plugins_dir.display()
        ))
    })?;

    let mut plugins: Vec<Arc<dyn BookPreprocessorPlugin>> = Vec::new();

    for entry_result in entries {
        let entry = match entry_result {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if path.is_dir() {
            let manifest_path = path.join("plugin.json");
            if manifest_path.is_file() {
                let content = match fs::read_to_string(&manifest_path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let manifest: PluginManifest = match serde_json::from_str(&content) {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if manifest.r#type == "preprocessor" {
                    let plugin = ExternalPreprocessorPlugin::new(manifest, path);
                    plugins.push(Arc::new(plugin));
                }
            }
        }
    }

    plugins.sort_by(|a, b| a.id().cmp(b.id()));
    Ok(plugins)
}
