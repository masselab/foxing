use crate::plugins::external::{ExternalPreprocessorPlugin, PluginManifest};
use async_trait::async_trait;
use domain::{BookPreprocessorPlugin, DomainError, PluginInstaller};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;
use zip::ZipArchive;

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
        if id == "builtin" {
            return Err(DomainError::ValidationError(
                "Cannot modify or overwrite built-in system plugin".to_string(),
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
        if name.contains("..") || name.starts_with('/') || name.starts_with('\\') || name.contains('\0') {
            return Err(DomainError::SecurityError(format!(
                "Suspicious zip entry path detected: {name}"
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl PluginInstaller for FsPluginInstaller {
    async fn install_from_archive(
        &self,
        archive_bytes: &[u8],
    ) -> Result<Arc<dyn BookPreprocessorPlugin>, DomainError> {
        if archive_bytes.is_empty() {
            return Err(DomainError::ValidationError(
                "Plugin archive is empty".to_string(),
            ));
        }

        const MAX_ARCHIVE_SIZE: usize = 50 * 1024 * 1024;
        if archive_bytes.len() > MAX_ARCHIVE_SIZE {
            return Err(DomainError::ValidationError(
                "Plugin archive exceeds maximum allowed size of 50 MB".to_string(),
            ));
        }

        if !self.plugins_dir.exists() {
            fs::create_dir_all(&self.plugins_dir).map_err(|e| {
                DomainError::StorageError(format!(
                    "Failed to create plugins directory '{}': {e}",
                    self.plugins_dir.display()
                ))
            })?;
        }

        let reader = Cursor::new(archive_bytes);
        let mut zip = ZipArchive::new(reader)
            .map_err(|e| DomainError::ExtractionError(format!("Invalid ZIP archive: {e}")))?;

        const MAX_FILE_COUNT: usize = 500;
        if zip.len() > MAX_FILE_COUNT {
            return Err(DomainError::SecurityError(
                "Plugin archive contains too many files".to_string(),
            ));
        }

        const MAX_TOTAL_UNCOMPRESSED_SIZE: u64 = 100 * 1024 * 1024;
        let mut total_uncompressed_size: u64 = 0;
        for i in 0..zip.len() {
            let file = zip.by_index(i).map_err(|e| {
                DomainError::ExtractionError(format!("Cannot inspect archive entry: {e}"))
            })?;
            Self::validate_zip_entry_name(file.name())?;
            total_uncompressed_size += file.size();
            if total_uncompressed_size > MAX_TOTAL_UNCOMPRESSED_SIZE {
                return Err(DomainError::SecurityError(
                    "Plugin uncompressed content exceeds 100 MB limit".to_string(),
                ));
            }
        }

        let temp_dir_name = format!(".tmp_install_{}", Uuid::new_v4());
        let temp_dir = self.plugins_dir.join(temp_dir_name);
        fs::create_dir_all(&temp_dir).map_err(|e| {
            DomainError::StorageError(format!("Failed to create temporary install dir: {e}"))
        })?;

        let extract_result = (|| -> Result<(PathBuf, PluginManifest), DomainError> {
            zip.extract(&temp_dir).map_err(|e| {
                DomainError::ExtractionError(format!("Failed to extract plugin archive: {e}"))
            })?;

            let direct_manifest = temp_dir.join("plugin.json");
            let (plugin_root, manifest_path) = if direct_manifest.is_file() {
                (temp_dir.clone(), direct_manifest)
            } else {
                let mut found = None;
                let entries = fs::read_dir(&temp_dir).map_err(|e| {
                    DomainError::StorageError(format!("Failed to read temp install dir: {e}"))
                })?;
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let sub_manifest = path.join("plugin.json");
                        if sub_manifest.is_file() {
                            found = Some((path, sub_manifest));
                            break;
                        }
                    }
                }
                found.ok_or_else(|| {
                    DomainError::ValidationError(
                        "Plugin archive must contain 'plugin.json' at root or inside top-level folder"
                            .to_string(),
                    )
                })?
            };

            let manifest_content = fs::read_to_string(&manifest_path).map_err(|e| {
                DomainError::ExtractionError(format!("Cannot read plugin.json: {e}"))
            })?;

            let manifest: PluginManifest = serde_json::from_str(&manifest_content).map_err(|e| {
                DomainError::ValidationError(format!("Invalid plugin.json format: {e}"))
            })?;

            Self::validate_id(&manifest.id)?;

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

            if let Some(entrypoint) = &manifest.entrypoint {
                let clean_ep = entrypoint.trim();
                if !clean_ep.is_empty() {
                    Self::validate_zip_entry_name(clean_ep)?;
                    let ep_path = plugin_root.join(clean_ep);
                    if !ep_path.is_file() {
                        return Err(DomainError::ValidationError(format!(
                            "Plugin entrypoint '{clean_ep}' declared in manifest does not exist"
                        )));
                    }

                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if let Ok(meta) = fs::metadata(&ep_path) {
                            let mut perms = meta.permissions();
                            perms.set_mode(0o755);
                            let _ = fs::set_permissions(&ep_path, perms);
                        }
                    }
                }
            }

            Ok((plugin_root, manifest))
        })();

        let (plugin_root, manifest) = match extract_result {
            Ok(res) => res,
            Err(e) => {
                let _ = fs::remove_dir_all(&temp_dir);
                return Err(e);
            }
        };

        let target_dir = self.plugins_dir.join(&manifest.id);
        if target_dir.exists() {
            let _ = fs::remove_dir_all(&target_dir);
        }

        let move_result = if plugin_root == temp_dir {
            fs::rename(&temp_dir, &target_dir)
        } else {
            let res = fs::rename(&plugin_root, &target_dir);
            let _ = fs::remove_dir_all(&temp_dir);
            res
        };

        if let Err(e) = move_result {
            return Err(DomainError::StorageError(format!(
                "Failed to finalize plugin installation to '{}': {e}",
                target_dir.display()
            )));
        }

        let plugin = ExternalPreprocessorPlugin::new(manifest, target_dir);
        Ok(Arc::new(plugin))
    }

    async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), DomainError> {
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
