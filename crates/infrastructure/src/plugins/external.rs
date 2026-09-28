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
        let fmt_str = format.extension();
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

        let fmt_str = format.extension();
        let config_json = serde_json::to_string(&config.values).map_err(|e| {
            DomainError::ValidationError(format!(
                "Plugin '{}' configuration cannot be serialized: {e}",
                self.manifest.id
            ))
        })?;

        let canonical_plugin_dir = canonicalize_existing(&self.plugin_dir, "plugin directory")?;
        let canonical_executable =
            canonicalize_existing(&self.plugin_dir.join(entrypoint.trim()), "plugin entrypoint")?;
        if !canonical_executable.starts_with(&canonical_plugin_dir) {
            return Err(DomainError::SecurityError(format!(
                "Plugin '{}' entrypoint escapes its directory",
                self.manifest.id
            )));
        }
        let canonical_input = canonicalize_existing(input_path, "plugin input")?;
        let output_parent = output_path.parent().ok_or_else(|| {
            DomainError::ValidationError("Plugin output path has no parent directory".to_string())
        })?;
        let output_name = output_path.file_name().ok_or_else(|| {
            DomainError::ValidationError("Plugin output path has no file name".to_string())
        })?;
        let canonical_output = canonicalize_existing(output_parent, "plugin output directory")?.join(output_name);

        let sandbox_dir = tempfile::tempdir().map_err(|e| {
            DomainError::StorageError(format!("Cannot create plugin working directory: {e}"))
        })?;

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

fn canonicalize_existing(path: &Path, role: &str) -> Result<PathBuf, DomainError> {
    std::fs::canonicalize(path).map_err(|e| {
        DomainError::StorageError(format!("Cannot resolve {role} '{}': {e}", path.display()))
    })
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
        let path = match entry_result {
            Ok(entry) => entry.path(),
            Err(error) => {
                tracing::warn!("Skipping unreadable plugins directory entry: {error}");
                continue;
            }
        };
        let manifest_path = path.join("plugin.json");
        if !path.is_dir() || !manifest_path.is_file() {
            continue;
        }
        let manifest = fs::read_to_string(&manifest_path)
            .map_err(|e| e.to_string())
            .and_then(|content| serde_json::from_str::<PluginManifest>(&content).map_err(|e| e.to_string()));
        match manifest {
            Ok(manifest) if manifest.r#type == "preprocessor" => {
                plugins.push(Arc::new(ExternalPreprocessorPlugin::new(manifest, path)));
            }
            Ok(manifest) => {
                tracing::warn!(
                    "Skipping plugin '{}': unsupported type '{}'",
                    manifest.id,
                    manifest.r#type
                );
            }
            Err(error) => {
                tracing::warn!("Skipping plugin manifest '{}': {error}", manifest_path.display());
            }
        }
    }

    plugins.sort_by(|a, b| a.id().cmp(b.id()));
    Ok(plugins)
}
