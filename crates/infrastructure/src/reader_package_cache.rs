use crate::epub_package::EpubPackage;
use domain::{ContentDigest, DomainError, PackageCacheUsage, StoredEpub};
use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;
use tokio::sync::OnceCell;
use uuid::Uuid;

const INDEXED_ENTRY_OVERHEAD_BYTES: u64 = 64;
const MIB: u64 = 1024 * 1024;

pub struct ReaderPackage {
    title: Option<String>,
    chapters: Vec<Option<String>>,
    media_types: HashMap<String, &'static str>,
    footprint_bytes: u64,
}

impl ReaderPackage {
    pub fn index(package: &EpubPackage, served_media_type: fn(&str) -> &'static str) -> Self {
        let mut media_types = HashMap::new();
        for (path, media_type) in package.manifest_media_types() {
            media_types
                .entry(path.to_string())
                .or_insert_with(|| served_media_type(media_type));
        }
        let chapters: Vec<Option<String>> = (0..package.chapter_count())
            .map(|index| package.chapter_path(index).map(str::to_string))
            .collect();
        let title = package.title().map(str::to_string);
        let footprint_bytes = indexed_bytes(media_types.keys().map(String::as_str))
            + indexed_bytes(chapters.iter().flatten().map(String::as_str))
            + indexed_bytes(title.as_deref());
        Self {
            title,
            chapters,
            media_types,
            footprint_bytes,
        }
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    pub fn chapter_path(&self, index: usize) -> Option<&str> {
        self.chapters.get(index)?.as_deref()
    }

    pub fn media_type_of(&self, entry_name: &str) -> Option<&'static str> {
        self.media_types.get(entry_name).copied()
    }

    pub fn footprint_bytes(&self) -> u64 {
        self.footprint_bytes
    }
}

fn indexed_bytes<'a>(texts: impl IntoIterator<Item = &'a str>) -> u64 {
    texts
        .into_iter()
        .map(|text| text.len() as u64 + INDEXED_ENTRY_OVERHEAD_BYTES)
        .sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageCacheLimits {
    pub max_packages: usize,
    pub max_bytes: u64,
}

impl PackageCacheLimits {
    pub const DEFAULT: Self = Self {
        max_packages: 64,
        max_bytes: 64 * MIB,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    size_bytes: u64,
    modified: SystemTime,
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        size_bytes: metadata.len(),
        modified: metadata.modified().ok()?,
    })
}

type PackageCell = Arc<OnceCell<Arc<ReaderPackage>>>;

struct CachedPackage {
    digest: ContentDigest,
    stamp: FileStamp,
    cell: PackageCell,
    footprint_bytes: u64,
    last_used: u64,
}

#[derive(Default)]
struct CacheState {
    packages: HashMap<Uuid, CachedPackage>,
    footprint_bytes: u64,
    clock: u64,
}

impl CacheState {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn remove(&mut self, file_id: &Uuid) {
        if let Some(removed) = self.packages.remove(file_id) {
            self.footprint_bytes -= removed.footprint_bytes;
        }
    }

    fn evict_until_within(&mut self, limits: PackageCacheLimits, kept: Uuid) {
        while self.packages.len() > limits.max_packages || self.footprint_bytes > limits.max_bytes {
            let least_recent = self
                .packages
                .iter()
                .filter(|(file_id, _)| **file_id != kept)
                .min_by_key(|(_, cached)| cached.last_used)
                .map(|(file_id, _)| *file_id);
            match least_recent {
                Some(file_id) => self.remove(&file_id),
                None => return,
            }
        }
    }
}

pub struct PackageCache {
    limits: PackageCacheLimits,
    state: Mutex<CacheState>,
    parses: AtomicU64,
}

impl PackageCache {
    pub fn new(limits: PackageCacheLimits) -> Self {
        Self {
            limits,
            state: Mutex::new(CacheState::default()),
            parses: AtomicU64::new(0),
        }
    }

    pub fn usage(&self) -> PackageCacheUsage {
        let state = self.locked();
        PackageCacheUsage {
            parses: self.parses.load(Ordering::Relaxed),
            packages: state.packages.len(),
            bytes: state.footprint_bytes,
        }
    }

    pub async fn package<Parse, Parsed>(
        &self,
        epub: &StoredEpub,
        parse: Parse,
    ) -> Result<Arc<ReaderPackage>, DomainError>
    where
        Parse: FnOnce() -> Parsed,
        Parsed: Future<Output = Result<ReaderPackage, DomainError>>,
    {
        let counted_parse = || {
            self.parses.fetch_add(1, Ordering::Relaxed);
            parse()
        };
        let (Some(digest), Some(stamp)) = (&epub.content_digest, file_stamp(&epub.local_path)) else {
            return counted_parse().await.map(Arc::new);
        };
        let cell = self.slot(epub.file_id, digest, stamp);
        let package = cell
            .get_or_try_init(|| async { counted_parse().await.map(Arc::new) })
            .await?
            .clone();
        self.settle(epub.file_id, &cell, &package);
        Ok(package)
    }

    fn locked(&self) -> MutexGuard<'_, CacheState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slot(&self, file_id: Uuid, digest: &ContentDigest, stamp: FileStamp) -> PackageCell {
        let mut state = self.locked();
        let now = state.tick();
        if let Some(cached) = state.packages.get_mut(&file_id) {
            if cached.digest == *digest && cached.stamp == stamp {
                cached.last_used = now;
                return cached.cell.clone();
            }
        }
        state.remove(&file_id);
        let cell = PackageCell::default();
        state.packages.insert(
            file_id,
            CachedPackage {
                digest: digest.clone(),
                stamp,
                cell: cell.clone(),
                footprint_bytes: 0,
                last_used: now,
            },
        );
        state.evict_until_within(self.limits, file_id);
        cell
    }

    fn settle(&self, file_id: Uuid, cell: &PackageCell, package: &ReaderPackage) {
        let mut state = self.locked();
        let Some(cached) = state.packages.get_mut(&file_id) else {
            return;
        };
        if !Arc::ptr_eq(&cached.cell, cell) || cached.footprint_bytes != 0 {
            return;
        }
        if package.footprint_bytes() > self.limits.max_bytes {
            state.remove(&file_id);
            return;
        }
        cached.footprint_bytes = package.footprint_bytes();
        state.footprint_bytes += package.footprint_bytes();
        state.evict_until_within(self.limits, file_id);
    }
}
