use crate::error::input_field;
use application::{UploadBookUseCase, UploadedBook};
use domain::{BookFormat, DomainError};
use futures_util::StreamExt;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::io::ReaderStream;

pub const FAILED_DIR: &str = "failed";
const DEFAULT_QUIET_PERIOD: Duration = Duration::from_secs(3);
const DEFAULT_RESCAN_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileSignature {
    len: u64,
    modified: Option<SystemTime>,
}

type Sightings = HashMap<PathBuf, FileSignature>;

#[derive(Debug)]
pub enum DroppedFileOutcome {
    Imported(Box<UploadedBook>),
    Failed {
        reason: DomainError,
        kept_at: Option<PathBuf>,
    },
}

pub struct AutoImport {
    dir: PathBuf,
    upload: Arc<UploadBookUseCase>,
    quiet_period: Duration,
    rescan_interval: Duration,
}

impl AutoImport {
    pub fn new(dir: PathBuf, upload: Arc<UploadBookUseCase>) -> Self {
        Self {
            dir,
            upload,
            quiet_period: DEFAULT_QUIET_PERIOD,
            rescan_interval: DEFAULT_RESCAN_INTERVAL,
        }
    }

    pub fn with_timings(mut self, quiet_period: Duration, rescan_interval: Duration) -> Self {
        self.quiet_period = quiet_period;
        self.rescan_interval = rescan_interval;
        self
    }

    pub fn spawn(self) -> JoinHandle<()> {
        let (changes, receiver) = mpsc::unbounded_channel();
        let watcher = self.watch(changes);
        tracing::info!(
            "Importing books dropped into '{}' automatically.",
            self.dir.display()
        );
        tokio::spawn(async move {
            let _watcher = watcher;
            self.run(receiver).await;
        })
    }

    fn watch(&self, changes: mpsc::UnboundedSender<()>) -> Option<RecommendedWatcher> {
        let started = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok() {
                let _ = changes.send(());
            }
        })
        .and_then(|mut watcher| {
            watcher
                .watch(&self.dir, RecursiveMode::NonRecursive)
                .map(|()| watcher)
        });
        match started {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                tracing::warn!(
                    "Cannot watch '{}' for new books ({error}); checking it every {} seconds instead.",
                    self.dir.display(),
                    self.rescan_interval.as_secs()
                );
                None
            }
        }
    }

    async fn run(&self, mut changes: mpsc::UnboundedReceiver<()>) {
        let mut sightings = self.scan(Sightings::new()).await;
        loop {
            let wait = if sightings.is_empty() {
                self.rescan_interval
            } else {
                self.quiet_period
            };
            tokio::select! {
                change = changes.recv() => {
                    if change.is_some() {
                        tokio::time::sleep(self.quiet_period).await;
                        while changes.try_recv().is_ok() {}
                    }
                }
                () = tokio::time::sleep(wait) => {}
            }
            sightings = self.scan(sightings).await;
        }
    }

    async fn scan(&self, previous: Sightings) -> Sightings {
        let mut unsettled = Sightings::new();
        let candidates = match self.candidates().await {
            Ok(candidates) => candidates,
            Err(error) => {
                tracing::warn!("Cannot list '{}': {error}", self.dir.display());
                return unsettled;
            }
        };
        for (path, format, signature) in candidates {
            if previous.get(&path) == Some(&signature) {
                self.import_settled(&path, format).await;
            } else {
                unsettled.insert(path, signature);
            }
        }
        unsettled
    }

    async fn candidates(&self) -> io::Result<Vec<(PathBuf, BookFormat, FileSignature)>> {
        let mut entries = tokio::fs::read_dir(&self.dir).await?;
        let mut candidates = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            let Some(format) = book_format(&path) else {
                continue;
            };
            let metadata = entry.metadata().await?;
            if metadata.is_file() {
                candidates.push((
                    path,
                    format,
                    FileSignature {
                        len: metadata.len(),
                        modified: metadata.modified().ok(),
                    },
                ));
            }
        }
        Ok(candidates)
    }

    async fn import_settled(&self, path: &Path, format: BookFormat) {
        match self.import_file(path, format).await {
            DroppedFileOutcome::Imported(imported) => {
                tracing::info!(
                    "Imported '{}' from '{}'.",
                    imported.book.title,
                    path.display()
                );
                if !imported.fields_to_check.is_empty() {
                    tracing::warn!(
                        "'{}' was imported with details to check, missing or unusable in the file: {}.",
                        imported.book.title,
                        imported
                            .fields_to_check
                            .iter()
                            .map(|field| input_field(*field).name(islands::Lang::En))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
            }
            DroppedFileOutcome::Failed { reason, kept_at } => tracing::warn!(
                "Cannot import '{}': {reason}. The file is now at '{}'.",
                path.display(),
                kept_at.as_deref().unwrap_or(path).display()
            ),
        }
    }

    pub async fn import_file(&self, path: &Path, format: BookFormat) -> DroppedFileOutcome {
        let imported = match tokio::fs::File::open(path).await {
            Ok(file) => {
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy())
                    .unwrap_or_default();
                self.upload
                    .execute(format, &file_name, ReaderStream::new(file).boxed())
                    .await
            }
            Err(error) => Err(DomainError::StorageError(error.to_string())),
        };
        match imported {
            Ok(imported) => {
                if let Err(error) = tokio::fs::remove_file(path).await {
                    tracing::warn!(
                        "Imported '{}' but cannot remove '{}' from the watched folder: {error}",
                        imported.book.title,
                        path.display()
                    );
                }
                DroppedFileOutcome::Imported(Box::new(imported))
            }
            Err(reason) => {
                let kept_at = match self.set_aside(path, &reason).await {
                    Ok(kept_at) => Some(kept_at),
                    Err(error) => {
                        tracing::warn!(
                            "Cannot move '{}' into '{FAILED_DIR}/': {error}",
                            path.display()
                        );
                        None
                    }
                };
                DroppedFileOutcome::Failed { reason, kept_at }
            }
        }
    }

    async fn set_aside(&self, path: &Path, reason: &DomainError) -> io::Result<PathBuf> {
        let failed_dir = self.dir.join(FAILED_DIR);
        tokio::fs::create_dir_all(&failed_dir).await?;
        let target = free_name(&failed_dir, path).await?;
        tokio::fs::rename(path, &target).await?;
        let mut reason_file = target.clone().into_os_string();
        reason_file.push(".error.txt");
        tokio::fs::write(reason_file, format!("{reason}\n")).await?;
        Ok(target)
    }
}

fn book_format(path: &Path) -> Option<BookFormat> {
    let name = path.file_name()?.to_str()?;
    if name.starts_with('.') {
        return None;
    }
    BookFormat::from_extension(path.extension()?.to_str()?).ok()
}

async fn free_name(dir: &Path, original: &Path) -> io::Result<PathBuf> {
    let stem = original
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = original
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let mut candidate = dir.join(format!("{stem}{extension}"));
    let mut copy = 2;
    while tokio::fs::try_exists(&candidate).await? {
        candidate = dir.join(format!("{stem} ({copy}){extension}"));
        copy += 1;
    }
    Ok(candidate)
}
