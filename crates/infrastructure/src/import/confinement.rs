use domain::{DomainError, ImportPathPolicy};
use std::path::{Path, PathBuf};

pub struct ConfinedImportRoot {
    root: Option<PathBuf>,
}

impl ConfinedImportRoot {
    pub fn new(root: Option<PathBuf>) -> Self {
        Self { root }
    }
}

impl ImportPathPolicy for ConfinedImportRoot {
    fn resolve(&self, requested: &Path) -> Result<PathBuf, DomainError> {
        let root = self.root.as_ref().ok_or_else(|| {
            DomainError::AuthorizationError(
                "Server-side path import is disabled: set IMPORT_ROOT to allow it".to_string(),
            )
        })?;
        let canonical_root = std::fs::canonicalize(root).map_err(|e| {
            DomainError::StorageError(format!(
                "IMPORT_ROOT '{}' is not accessible: {e}",
                root.display()
            ))
        })?;
        let candidate = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            canonical_root.join(requested)
        };
        let canonical_candidate = std::fs::canonicalize(&candidate).map_err(|_| {
            DomainError::NotFound(format!("Path does not exist: {}", requested.display()))
        })?;
        if !canonical_candidate.starts_with(&canonical_root) {
            return Err(DomainError::SecurityError(format!(
                "Import path must stay inside IMPORT_ROOT ({})",
                canonical_root.display()
            )));
        }
        Ok(canonical_candidate)
    }
}
