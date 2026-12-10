use async_trait::async_trait;
use domain::{
    ByteStream, ContentDigest, DomainError, FileFingerprint, FileStorage, StaticByteStream,
    StoredFile,
};
use futures_util::{StreamExt, TryStreamExt};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use tokio::fs;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::codec::{BytesCodec, FramedRead};

const MAX_DIRECTORY_CLAIMS: usize = 1000;
const MAX_PARENT_RECREATIONS: usize = 3;

async fn create_directory_under_fresh_parent(full_path: &Path) -> std::io::Result<()> {
    let mut attempts = 0;
    loop {
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).await?;
        }
        match fs::create_dir(full_path).await {
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && attempts < MAX_PARENT_RECREATIONS =>
            {
                attempts += 1;
            }
            outcome => return outcome,
        }
    }
}

fn stream_read_error(error: std::io::Error) -> DomainError {
    match error.kind() {
        std::io::ErrorKind::ConnectionAborted => {
            DomainError::IncompleteUpload(format!("Upload stream ended early: {error}"))
        }
        _ => DomainError::StorageError(format!("Stream read error: {error}")),
    }
}

pub fn fingerprint_local_file(path: &Path) -> Result<FileFingerprint, DomainError> {
    let mut file = std::fs::File::open(path).map_err(|e| {
        DomainError::StorageError(format!(
            "Failed to open '{}' for hashing: {e}",
            path.display()
        ))
    })?;
    let mut hasher = Sha256::new();
    let size_bytes = std::io::copy(&mut file, &mut hasher).map_err(|e| {
        DomainError::StorageError(format!("Failed to hash '{}': {e}", path.display()))
    })?;
    Ok(FileFingerprint {
        digest: ContentDigest::from_hex(format!("{:x}", hasher.finalize()))?,
        size_bytes,
    })
}

const MAX_PATH_COMPONENT_BYTES: usize = 200;

fn trim_unsafe_edges(component: &str) -> &str {
    component.trim_matches(|c| c == '.' || c == ' ' || c == '_')
}

fn truncate_to_byte_budget(component: &str, budget: usize) -> &str {
    &component[..component.floor_char_boundary(budget)]
}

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
            return Err(DomainError::ValidationError(
                "Relative path cannot be empty".to_string(),
            ));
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

struct OpenLocalFile {
    file: fs::File,
    size_bytes: u64,
}

#[async_trait]
impl StoredFile for OpenLocalFile {
    fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    async fn into_stream(
        self: Box<Self>,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let mut file = self.file;
        file.seek(std::io::SeekFrom::Start(start))
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to seek file: {e}")))?;
        let stream: StaticByteStream = FramedRead::new(file.take(length), BytesCodec::new())
            .map_ok(|bytes_mut| bytes_mut.freeze())
            .boxed();
        Ok(stream)
    }
}

#[async_trait]
impl FileStorage for LocalFileStorage {
    async fn save_file(
        &self,
        relative_path: &str,
        mut stream: ByteStream<'_>,
    ) -> Result<u64, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).await.map_err(|e| {
                DomainError::StorageError(format!("Failed to create directories: {e}"))
            })?;
        }

        let mut file = fs::File::create(&full_path)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to create file: {e}")))?;

        let mut total_bytes = 0u64;

        while let Some(chunk_result) = stream.next().await {
            let chunk = chunk_result.map_err(stream_read_error)?;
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
            fs::create_dir_all(parent).await.map_err(|e| {
                DomainError::StorageError(format!("Failed to create directories: {e}"))
            })?;
        }

        fs::write(&full_path, data)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to write bytes: {e}")))?;

        Ok(data.len() as u64)
    }

    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        if !full_path.exists() {
            return Err(DomainError::NotFound(format!(
                "File not found: {relative_path}"
            )));
        }

        let file = fs::File::open(&full_path)
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to open file: {e}")))?;

        let stream: StaticByteStream = FramedRead::new(file, BytesCodec::new())
            .map_ok(|bytes_mut| bytes_mut.freeze())
            .boxed();

        Ok(stream)
    }

    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;
        let file = fs::File::open(&full_path)
            .await
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    DomainError::NotFound(format!("File not found: {relative_path}"))
                }
                _ => DomainError::StorageError(format!("Failed to open file: {e}")),
            })?;
        let size_bytes = file
            .metadata()
            .await
            .map_err(|e| DomainError::StorageError(format!("Failed to read file metadata: {e}")))?
            .len();
        Ok(Box::new(OpenLocalFile { file, size_bytes }))
    }

    async fn move_file(
        &self,
        from_relative_path: &str,
        to_relative_path: &str,
    ) -> Result<(), DomainError> {
        let from_full = self.resolve_safe_path(from_relative_path)?;
        let to_full = self.resolve_safe_path(to_relative_path)?;

        if let Some(parent) = to_full.parent() {
            fs::create_dir_all(parent).await.map_err(|e| {
                DomainError::StorageError(format!("Failed to create target directory: {e}"))
            })?;
        }

        match fs::hard_link(&from_full, &to_full).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(DomainError::Conflict(format!(
                    "Refusing to overwrite existing file '{to_relative_path}'"
                )));
            }
            Err(error) => {
                return Err(DomainError::StorageError(format!(
                    "Failed to move file: {error}"
                )));
            }
        }
        fs::remove_file(&from_full).await.map_err(|e| {
            DomainError::StorageError(format!("Failed to remove moved source: {e}"))
        })?;

        Ok(())
    }

    async fn replace_file(
        &self,
        from_relative_path: &str,
        to_relative_path: &str,
    ) -> Result<(), DomainError> {
        let from_full = self.resolve_safe_path(from_relative_path)?;
        let to_full = self.resolve_safe_path(to_relative_path)?;
        fs::rename(&from_full, &to_full).await.map_err(|e| {
            DomainError::StorageError(format!(
                "Failed to replace '{to_relative_path}' with '{from_relative_path}': {e}"
            ))
        })
    }

    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;

        match fs::remove_file(&full_path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(DomainError::StorageError(format!(
                "Failed to delete file '{relative_path}': {error}"
            ))),
        }
    }

    async fn fingerprint(&self, relative_path: &str) -> Result<FileFingerprint, DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;
        tokio::task::spawn_blocking(move || fingerprint_local_file(&full_path))
            .await
            .map_err(|e| DomainError::StorageError(format!("Hashing task failed: {e}")))?
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        for attempt in 1..=MAX_DIRECTORY_CLAIMS {
            let candidate = if attempt == 1 {
                relative_base.to_string()
            } else {
                format!("{relative_base} ({attempt})")
            };
            let full_path = self.resolve_safe_path(&candidate)?;
            match create_directory_under_fresh_parent(&full_path).await {
                Ok(()) => return Ok(candidate),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(DomainError::StorageError(format!(
                        "Failed to create directory '{candidate}': {error}"
                    )));
                }
            }
        }
        Err(DomainError::Conflict(format!(
            "No free directory name for '{relative_base}' after {MAX_DIRECTORY_CLAIMS} attempts"
        )))
    }

    async fn remove_empty_directory(&self, relative_path: &str) -> Result<(), DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;
        match fs::remove_dir(&full_path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(DomainError::StorageError(format!(
                "Failed to remove directory '{relative_path}': {error}"
            ))),
        }
    }

    async fn prune_directory_if_empty(&self, relative_path: &str) -> Result<(), DomainError> {
        let full_path = self.resolve_safe_path(relative_path)?;
        match fs::remove_dir(&full_path).await {
            Ok(()) => Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                ) =>
            {
                Ok(())
            }
            Err(error) => Err(DomainError::StorageError(format!(
                "Failed to prune directory '{relative_path}': {error}"
            ))),
        }
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        let sanitized: String = name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' | '~' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();

        let trimmed = trim_unsafe_edges(truncate_to_byte_budget(
            trim_unsafe_edges(&sanitized),
            MAX_PATH_COMPONENT_BYTES,
        ));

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
