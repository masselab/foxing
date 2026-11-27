use domain::{DeletedBook, DomainError, FileStorage, LibraryUnitOfWork};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

const PRESERVED_TOP_DIRS: [&str; 3] = ["library", "tmp", "outgoing"];

pub struct DeleteBookUseCase {
    catalog: Arc<dyn LibraryUnitOfWork>,
    file_storage: Arc<dyn FileStorage>,
}

impl DeleteBookUseCase {
    pub fn new(catalog: Arc<dyn LibraryUnitOfWork>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            catalog,
            file_storage,
        }
    }

    pub async fn execute(&self, book_id: Uuid) -> Result<DeletedBook, DomainError> {
        let deleted = self.catalog.delete_book(book_id).await?;
        self.remove_stored_files(&deleted).await;
        Ok(deleted)
    }

    async fn remove_stored_files(&self, deleted: &DeletedBook) {
        let mut paths = BTreeSet::new();
        for path in &deleted.file_paths {
            paths.insert(path.as_str());
        }
        if let Some(cover_path) = deleted.cover_path.as_deref() {
            paths.insert(cover_path);
        }

        for path in &paths {
            if let Err(error) = self.file_storage.delete_file(path).await {
                tracing::warn!(
                    book_id = %deleted.book_id,
                    path = %path,
                    "Book deleted from database, but could not remove stored file: {error}"
                );
            }
        }

        for dir in prunable_directories(paths.into_iter()) {
            if let Err(error) = self.file_storage.prune_directory_if_empty(&dir).await {
                tracing::warn!(
                    book_id = %deleted.book_id,
                    directory = %dir,
                    "Book deleted from database, but could not prune empty directory: {error}"
                );
            }
        }
    }
}

fn prunable_directories<'a>(file_paths: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut dirs = BTreeSet::new();
    for file_path in file_paths {
        let mut current = Path::new(file_path).parent();
        while let Some(parent) = current {
            let Some(as_str) = parent.to_str() else {
                break;
            };
            if as_str.is_empty() || as_str == "." || PRESERVED_TOP_DIRS.contains(&as_str) {
                break;
            }
            dirs.insert(as_str.to_string());
            current = parent.parent();
        }
    }
    let mut ordered: Vec<String> = dirs.into_iter().collect();
    ordered.sort_by(|left, right| {
        let left_depth = Path::new(left).components().count();
        let right_depth = Path::new(right).components().count();
        right_depth.cmp(&left_depth).then_with(|| left.cmp(right))
    });
    ordered
}
