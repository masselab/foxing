use domain::{DomainError, FileStorage, StaticByteStream};
use futures_util::TryStreamExt;

pub(crate) async fn read_prefix(
    storage: &dyn FileStorage,
    relative_path: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, DomainError> {
    let stored = storage.open_file(relative_path).await?;
    let length = stored.size_bytes().min(max_bytes);
    collect(stored.into_stream(0, length).await?, length).await
}

pub(crate) async fn read_whole(
    storage: &dyn FileStorage,
    relative_path: &str,
    max_bytes: u64,
    too_large: impl FnOnce(u64) -> DomainError,
) -> Result<Vec<u8>, DomainError> {
    let stored = storage.open_file(relative_path).await?;
    let length = stored.size_bytes();
    if length > max_bytes {
        return Err(too_large(length));
    }
    collect(stored.into_stream(0, length).await?, length).await
}

async fn collect(stream: StaticByteStream, length: u64) -> Result<Vec<u8>, DomainError> {
    let capacity = usize::try_from(length).map_err(|_| {
        DomainError::TooLarge(format!(
            "A stored file of {length} bytes does not fit in memory"
        ))
    })?;
    stream
        .try_fold(
            Vec::with_capacity(capacity),
            |mut bytes, chunk| async move {
                bytes.extend_from_slice(&chunk);
                Ok(bytes)
            },
        )
        .await
        .map_err(|e| DomainError::StorageError(format!("Failed to read stored file: {e}")))
}
