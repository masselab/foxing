use async_trait::async_trait;
use domain::{ByteStream, DomainError, FileStorage, StaticByteStream};
use futures_util::{StreamExt, TryStreamExt};
use std::path::{Component, Path, PathBuf};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio_util::codec::{BytesCodec, FramedRead};

#[derive(Clone)]
pub struct LocalFileStorage {
    base_dir: PathBuf,
}

impl LocalFileStorage {
    pub fn new(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
        }
    }

    fn resolve_safe_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        let path = Path::new(relative_path);

        if path.as_os_str().is_empty() {
            return Err(DomainError::ValidationError("Relative path cannot be empty".to_string()));
        }

        for component in path.components() {
            match component {
                Component::Normal(_) => {}
                Component::CurDir => {}
                _ => {
                    return Err(DomainError::SecurityError(format!(
                        "Path traversal attempt detected in path: '{relative_path}'"
                    )));
                }
            }
        }

        let full_path = self.base_dir.join(path);
        Ok(full_path)
    }
}

#[async_trait]
impl FileStorage for LocalFileStorage {
    async fn save_file(&self, relative_path: &str, mut stream: ByteStream<'_>) -> Result<u64, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to create directories: {e}")))?;
        }

        let mut file = fs::File::create(&full_path)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to create file: {e}")))?;

        let mut total_bytes = 0u64;

        while let Some(chunk_result) = stream.next().await {
            let chunk = chunk_result.map_err(|e| DomainError::StorageError(format!("Stream read error: {e}")))?;
            total_bytes += chunk.len() as u64;
            file.write_all(&chunk)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to write chunk: {e}")))?;
        }

        file.flush()
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to flush file: {e}")))?;

        Ok(total_bytes)
    }

    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to create directories: {e}")))?;
        }

        fs::write(&full_path, data)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to write bytes: {e}")))?;

        Ok(data.len() as u64)
    }

    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if !full_path.exists() {
            return Err(DomainError::NotFound(format!("File not found: {relative_path}")));
        }

        let file = fs::File::open(&full_path)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to open file: {e}")))?;

        let stream: StaticByteStream = FramedRead::new(file, BytesCodec::new())
            .map_ok(|bytes_mut| bytes_mut.freeze())
            .boxed();

        Ok(stream)
    }

    async fn move_file(&self, from_relative_path: &str, to_relative_path: &str) -> Result<(), DomainError> {
        let from_full = self.resolve_safe_path(from_relative_path)?;
        let to_full = self.resolve_safe_path(to_relative_path)?;

        if let Some(parent) = to_full.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to create target directory: {e}")))?;
        }

        fs::rename(&from_full, &to_full)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to move file: {e}")))?;

        Ok(())
    }

    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if full_path.exists() {
            fs::remove_file(&full_path)
                .await
                .map_err(|e| DomainError::StorageError(format!("Failed to delete file: {e}")))?;
        }

        Ok(())
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        let sanitized: String = name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();

        let trimmed = sanitized.trim_matches(|c| c == '.' || c == ' ' || c == '_');

        if trimmed.is_empty() {
            Err(DomainError::ValidationError(format!(
                "Path component '{name}' cannot be empty or contain only unsafe characters"
            )))
        } else {
            Ok(trimmed.to_string())
        }
    }

    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        self.resolve_safe_path(relative_path)
    }
}
