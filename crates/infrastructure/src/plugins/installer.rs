use crate::archive::{extract_bounded, open_bounded, ArchiveLimits};
use crate::plugins::external::{ExternalPreprocessorPlugin, PluginManifest};
use async_trait::async_trait;
use domain::{BookPreprocessorPlugin, DomainError, PluginInstaller};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const MAX_ARCHIVE_BYTES: usize = 50 * 1024 * 1024;

#[derive(Clone)]
pub struct FsPluginInstaller {
    plugins_dir: PathBuf,
}

impl FsPluginInstaller {
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        Self {
            plugins_dir: plugins_dir.into(),
        }
    }

    fn validate_id(id: &str) -> Result<(), DomainError> {
        if id.is_empty() || id.len() > 64 {
            return Err(DomainError::ValidationError(
                "Plugin ID must be between 1 and 64 characters".to_string(),
            ));
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(DomainError::ValidationError(
                "Plugin ID must contain only alphanumeric characters, underscores or hyphens"
                    .to_string(),
            ));
        }
        Ok(())
    }

    fn validate_zip_entry_name(name: &str) -> Result<(), DomainError> {
        if name.contains("..")
            || name.starts_with('/')
            || name.starts_with('\\')
            || name.contains('\0')
        {
            return Err(DomainError::SecurityError(format!(
                "Suspicious zip entry path detected: {name}"
            )));
        }
        Ok(())
    }
}

impl FsPluginInstaller {
    fn locate_manifest(staging_dir: &Path) -> Result<(PathBuf, PluginManifest), DomainError> {
        let plugin_root = if staging_dir.join("plugin.json").is_file() {
            staging_dir.to_path_buf()
        } else {
            let entries = fs::read_dir(staging_dir).map_err(|e| {
                DomainError::StorageError(format!("Failed to read temp install dir: {e}"))
            })?;
            let mut nested_root = None;
            for entry in entries {
                let path = entry
                    .map_err(|e| {
                        DomainError::StorageError(format!("Failed to read temp install dir: {e}"))
                    })?
                    .path();
                if path.is_dir() && path.join("plugin.json").is_file() {
                    nested_root = Some(path);
                    break;
                }
            }
            nested_root.ok_or_else(|| {
                DomainError::ValidationError(
                    "Plugin archive must contain 'plugin.json' at root or inside top-level folder"
                        .to_string(),
                )
            })?
        };

        let manifest_content = fs::read_to_string(plugin_root.join("plugin.json"))
            .map_err(|e| DomainError::ExtractionError(format!("Cannot read plugin.json: {e}")))?;
        let manifest: PluginManifest = serde_json::from_str(&manifest_content).map_err(|e| {
            DomainError::ValidationError(format!("Invalid plugin.json format: {e}"))
        })?;

        Self::validate_id(&manifest.id)?;
        manifest.validate()?;
        if manifest.name.trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Plugin name cannot be empty".to_string(),
            ));
        }
        if manifest.version.trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Plugin version cannot be empty".to_string(),
            ));
        }
        Ok((plugin_root, manifest))
    }

    fn prepare_entrypoint(
        plugin_root: &Path,
        manifest: &PluginManifest,
    ) -> Result<(), DomainError> {
        let Some(entrypoint) = manifest
            .entrypoint
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
        else {
            return Ok(());
        };
        Self::validate_zip_entry_name(entrypoint)?;
        let entrypoint_path = plugin_root.join(entrypoint);
        let is_regular_file = fs::symlink_metadata(&entrypoint_path)
            .map(|meta| meta.file_type().is_file())
            .unwrap_or(false);
        if !is_regular_file {
            return Err(DomainError::ValidationError(format!(
                "Plugin entrypoint '{entrypoint}' declared in manifest is not a regular file"
            )));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&entrypoint_path, fs::Permissions::from_mode(0o755)).map_err(
                |e| {
                    DomainError::StorageError(format!(
                        "Cannot mark plugin entrypoint executable: {e}"
                    ))
                },
            )?;
        }
        Ok(())
    }

    fn replace_directory(&self, source: &Path, target: &Path) -> Result<(), DomainError> {
        let backup = if target.exists() {
            let backup = self
                .plugins_dir
                .join(format!(".tmp_replaced_{}", Uuid::new_v4()));
            fs::rename(target, &backup).map_err(|e| {
                DomainError::StorageError(format!(
                    "Cannot move existing plugin '{}' aside: {e}",
                    target.display()
                ))
            })?;
            Some(backup)
        } else {
            None
        };

        if let Err(install_error) = fs::rename(source, target) {
            if let Some(backup) = &backup {
                fs::rename(backup, target).map_err(|restore_error| {
                    DomainError::StorageError(format!(
                        "Plugin install failed ({install_error}) and the previous version could not be restored from '{}': {restore_error}",
                        backup.display()
                    ))
                })?;
            }
            return Err(DomainError::StorageError(format!(
                "Failed to finalize plugin installation to '{}': {install_error}",
                target.display()
            )));
        }

        if let Some(backup) = backup {
            if let Err(cleanup_error) = fs::remove_dir_all(&backup) {
                tracing::warn!(
                    "Replaced plugin kept a stale backup at '{}': {cleanup_error}",
                    backup.display()
                );
            }
        }
        Ok(())
    }
}

impl FsPluginInstaller {
    fn install_blocking(
        &self,
        archive_bytes: &[u8],
    ) -> Result<Arc<dyn BookPreprocessorPlugin>, DomainError> {
        if archive_bytes.is_empty() {
            return Err(DomainError::ValidationError(
                "Plugin archive is empty".to_string(),
            ));
        }
        if archive_bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(DomainError::ValidationError(
                "Plugin archive exceeds maximum allowed size of 50 MB".to_string(),
            ));
        }

        fs::create_dir_all(&self.plugins_dir).map_err(|e| {
            DomainError::StorageError(format!(
                "Failed to create plugins directory '{}': {e}",
                self.plugins_dir.display()
            ))
        })?;

        let mut archive = open_bounded(Cursor::new(archive_bytes), ArchiveLimits::PLUGIN)?;
        let staging = tempfile::Builder::new()
            .prefix(".tmp_install_")
            .tempdir_in(&self.plugins_dir)
            .map_err(|e| {
                DomainError::StorageError(format!("Failed to create temporary install dir: {e}"))
            })?;
        extract_bounded(&mut archive, staging.path(), ArchiveLimits::PLUGIN)?;

        let (plugin_root, manifest) = Self::locate_manifest(staging.path())?;
        Self::prepare_entrypoint(&plugin_root, &manifest)?;

        let target_dir = self.plugins_dir.join(&manifest.id);
        self.replace_directory(&plugin_root, &target_dir)?;

        Ok(Arc::new(ExternalPreprocessorPlugin::new(
            manifest, target_dir,
        )))
    }

    fn uninstall_blocking(&self, plugin_id: &str) -> Result<(), DomainError> {
        Self::validate_id(plugin_id)?;
        let target_dir = self.plugins_dir.join(plugin_id);
        if !target_dir.exists() {
            return Err(DomainError::NotFound(format!(
                "Plugin '{plugin_id}' not found"
            )));
        }

        fs::remove_dir_all(&target_dir).map_err(|e| {
            DomainError::StorageError(format!(
                "Failed to delete plugin directory '{}': {e}",
                target_dir.display()
            ))
        })?;

        Ok(())
    }
}

#[async_trait]
impl PluginInstaller for FsPluginInstaller {
    async fn install_from_archive(
        &self,
        archive_bytes: Vec<u8>,
    ) -> Result<Arc<dyn BookPreprocessorPlugin>, DomainError> {
        let installer = self.clone();
        tokio::task::spawn_blocking(move || installer.install_blocking(&archive_bytes))
            .await
            .map_err(|e| DomainError::StorageError(format!("Plugin install task failed: {e}")))?
    }

    async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), DomainError> {
        let installer = self.clone();
        let plugin_id = plugin_id.to_string();
        tokio::task::spawn_blocking(move || installer.uninstall_blocking(&plugin_id))
            .await
            .map_err(|e| DomainError::StorageError(format!("Plugin uninstall task failed: {e}")))?
    }
}
