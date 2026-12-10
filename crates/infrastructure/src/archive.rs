use domain::DomainError;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use zip::read::ZipFile;
use zip::ZipArchive;

const COPY_BUFFER_BYTES: usize = 64 * 1024;

fn inflate_error(name: &str, error: &std::io::Error) -> DomainError {
    if error.kind() == std::io::ErrorKind::InvalidData
        && error
            .to_string()
            .contains("larger than its declared uncompressed size")
    {
        return DomainError::SecurityError(format!(
            "Archive entry '{name}' inflates beyond its declared size"
        ));
    }
    DomainError::ExtractionError(format!("Cannot inflate '{name}': {error}"))
}

pub fn entry_name<R: Read + ?Sized>(entry: &ZipFile<'_, R>) -> String {
    match entry.name() {
        Ok(name) => name.into_owned(),
        Err(_) => String::from_utf8_lossy(entry.name_raw()).into_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveLimits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
}

impl ArchiveLimits {
    pub const EPUB: Self = Self {
        max_entries: 10_000,
        max_entry_bytes: 256 * 1024 * 1024,
        max_total_bytes: 1024 * 1024 * 1024,
    };

    pub const PLUGIN: Self = Self {
        max_entries: 500,
        max_entry_bytes: 50 * 1024 * 1024,
        max_total_bytes: 100 * 1024 * 1024,
    };

    pub const CALIBRE_LIBRARY: Self = Self {
        max_entries: 200_000,
        max_entry_bytes: 1024 * 1024 * 1024,
        max_total_bytes: 2 * 1024 * 1024 * 1024,
    };
}

pub struct DecompressionBudget {
    limits: ArchiveLimits,
    consumed: u64,
}

impl DecompressionBudget {
    pub fn new(limits: ArchiveLimits) -> Self {
        Self {
            limits,
            consumed: 0,
        }
    }

    pub fn read_entry<R: Read + ?Sized>(
        &mut self,
        entry: &mut ZipFile<'_, R>,
    ) -> Result<Vec<u8>, DomainError> {
        let mut buffer = Vec::new();
        self.copy_entry(entry, &mut buffer)?;
        Ok(buffer)
    }

    pub fn copy_entry<R: Read + ?Sized>(
        &mut self,
        entry: &mut ZipFile<'_, R>,
        sink: &mut impl Write,
    ) -> Result<u64, DomainError> {
        self.copy_entry_window(entry, 0, u64::MAX, sink)
    }

    pub fn copy_entry_window<R: Read + ?Sized>(
        &mut self,
        entry: &mut ZipFile<'_, R>,
        start: u64,
        length: u64,
        sink: &mut impl Write,
    ) -> Result<u64, DomainError> {
        let name = entry_name(entry);
        let window_end = start.saturating_add(length);
        let mut chunk = vec![0u8; COPY_BUFFER_BYTES];
        let mut entry_bytes = 0u64;
        let mut written = 0u64;
        while entry_bytes < window_end {
            let read = entry
                .read(&mut chunk)
                .map_err(|e| inflate_error(&name, &e))?;
            if read == 0 {
                break;
            }
            let chunk_start = entry_bytes;
            entry_bytes += read as u64;
            self.consumed += read as u64;
            if entry_bytes > self.limits.max_entry_bytes {
                return Err(DomainError::SecurityError(format!(
                    "Archive entry '{name}' inflates beyond {} bytes",
                    self.limits.max_entry_bytes
                )));
            }
            if self.consumed > self.limits.max_total_bytes {
                return Err(DomainError::SecurityError(format!(
                    "Archive inflates beyond {} bytes",
                    self.limits.max_total_bytes
                )));
            }
            let keep_from = start.saturating_sub(chunk_start).min(read as u64) as usize;
            let keep_to = (window_end - chunk_start).min(read as u64) as usize;
            if keep_from < keep_to {
                sink.write_all(&chunk[keep_from..keep_to]).map_err(|e| {
                    DomainError::StorageError(format!("Cannot write '{name}': {e}"))
                })?;
                written += (keep_to - keep_from) as u64;
            }
        }
        Ok(written)
    }
}

pub fn open_bounded<R: Read + Seek>(
    reader: R,
    limits: ArchiveLimits,
) -> Result<ZipArchive<R>, DomainError> {
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| DomainError::ExtractionError(format!("Invalid ZIP archive: {e}")))?;
    if archive.len() > limits.max_entries {
        return Err(DomainError::SecurityError(format!(
            "Archive contains {} entries (limit {})",
            archive.len(),
            limits.max_entries
        )));
    }
    let mut declared_total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|e| {
            DomainError::ExtractionError(format!("Cannot inspect archive entry: {e}"))
        })?;
        if entry.enclosed_name().is_none() {
            return Err(DomainError::SecurityError(format!(
                "Suspicious archive entry path: {}",
                entry_name(&entry)
            )));
        }
        if entry.is_symlink() {
            return Err(DomainError::SecurityError(format!(
                "Symbolic link entries are not allowed: {}",
                entry_name(&entry)
            )));
        }
        if entry.size() > limits.max_entry_bytes {
            return Err(DomainError::SecurityError(format!(
                "Archive entry '{}' declares {} bytes (limit {})",
                entry_name(&entry),
                entry.size(),
                limits.max_entry_bytes
            )));
        }
        declared_total = declared_total.saturating_add(entry.size());
        if declared_total > limits.max_total_bytes {
            return Err(DomainError::SecurityError(format!(
                "Archive declares more than {} uncompressed bytes",
                limits.max_total_bytes
            )));
        }
    }
    Ok(archive)
}

pub fn open_bounded_file(
    path: &Path,
    limits: ArchiveLimits,
) -> Result<ZipArchive<File>, DomainError> {
    let file = File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            DomainError::NotFound("The stored file is missing from the library".to_string())
        }
        _ => DomainError::StorageError(format!("Cannot open archive '{}': {e}", path.display())),
    })?;
    open_bounded(file, limits)
}

pub fn open_verified_file(
    path: &Path,
    limits: ArchiveLimits,
) -> Result<ZipArchive<File>, DomainError> {
    let mut archive = open_bounded_file(path, limits)?;
    verify_inflated_sizes(&mut archive, limits)?;
    Ok(archive)
}

pub fn verify_inflated_sizes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    limits: ArchiveLimits,
) -> Result<(), DomainError> {
    let mut budget = DecompressionBudget::new(limits);
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| DomainError::ExtractionError(format!("Cannot read archive entry: {e}")))?;
        let declared = entry.size();
        let inflated = budget.copy_entry(&mut entry, &mut std::io::sink())?;
        if inflated != declared {
            return Err(DomainError::SecurityError(format!(
                "Archive entry '{}' declares {declared} bytes but inflates to {inflated}",
                entry_name(&entry)
            )));
        }
    }
    Ok(())
}

pub fn extract_bounded<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    target_dir: &Path,
    limits: ArchiveLimits,
) -> Result<Vec<PathBuf>, DomainError> {
    let mut budget = DecompressionBudget::new(limits);
    let mut written = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| DomainError::ExtractionError(format!("Cannot read archive entry: {e}")))?;
        let relative = entry.enclosed_name().ok_or_else(|| {
            DomainError::SecurityError(format!(
                "Suspicious archive entry path: {}",
                entry_name(&entry)
            ))
        })?;
        let destination = target_dir.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&destination)
                .map_err(|e| DomainError::StorageError(format!("Cannot create directory: {e}")))?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| DomainError::StorageError(format!("Cannot create directory: {e}")))?;
        }
        let mut output = File::create(&destination)
            .map_err(|e| DomainError::StorageError(format!("Cannot create file: {e}")))?;
        budget.copy_entry(&mut entry, &mut output)?;
        written.push(destination);
    }
    Ok(written)
}
