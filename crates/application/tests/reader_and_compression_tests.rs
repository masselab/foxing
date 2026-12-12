use application::use_cases::{CompressBookUseCase, ReadBookChapterUseCase};
use async_trait::async_trait;
use domain::{
    BookCompressor, BookContentReader, BookFile, BookFileRepository, BookFormat, BookResource,
    ByteStream, ChapterLocation, ContentDigest, DomainError, EpubChapter, FileFingerprint,
    FileStorage, PackageCacheUsage, StaticByteStream, StoredEpub, StoredFile, TocEntry,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct MockBookFileRepo {
    files: Mutex<HashMap<Uuid, BookFile>>,
    contents: Mutex<HashMap<Uuid, FileFingerprint>>,
}

impl MockBookFileRepo {
    fn store(&self, file: &BookFile) {
        self.files.lock().unwrap().insert(file.id, file.clone());
    }
}

#[async_trait]
impl BookFileRepository for MockBookFileRepo {
    async fn content_digest(&self, _id: Uuid) -> Result<Option<ContentDigest>, DomainError> {
        Ok(None)
    }

    async fn update_content(&self, id: Uuid, content: &FileFingerprint) -> Result<(), DomainError> {
        let mut files = self.files.lock().unwrap();
        if let Some(f) = files.get_mut(&id) {
            f.size_bytes = content.size_bytes;
        }
        self.contents.lock().unwrap().insert(id, content.clone());
        Ok(())
    }

    async fn list_without_digest(&self) -> Result<Vec<BookFile>, DomainError> {
        Ok(Vec::new())
    }

    async fn record_missing_digest(
        &self,
        _id: Uuid,
        _digest: &ContentDigest,
    ) -> Result<(), DomainError> {
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError> {
        let files = self.files.lock().unwrap();
        Ok(files.get(&id).cloned())
    }

    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError> {
        let files = self.files.lock().unwrap();
        Ok(files
            .values()
            .filter(|f| f.book_id == book_id)
            .cloned()
            .collect())
    }

    async fn find_by_digest(
        &self,
        _digest: &domain::ContentDigest,
    ) -> Result<Option<BookFile>, DomainError> {
        Ok(None)
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        let mut files = self.files.lock().unwrap();
        files.remove(&id);
        Ok(())
    }
}

struct MockFileStorage;

#[async_trait]
impl FileStorage for MockFileStorage {
    async fn save_file(&self, _path: &str, _stream: ByteStream<'_>) -> Result<u64, DomainError> {
        Ok(100)
    }

    async fn save_bytes(&self, _path: &str, _data: &[u8]) -> Result<u64, DomainError> {
        Ok(100)
    }

    async fn get_file_stream(&self, _path: &str) -> Result<StaticByteStream, DomainError> {
        let empty_stream: StaticByteStream = futures_util::stream::empty().boxed();
        Ok(empty_stream)
    }

    async fn move_file(&self, _from: &str, _to: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn replace_file(&self, _from: &str, _to: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError> {
        Err(DomainError::NotFound(format!(
            "File not found: {relative_path}"
        )))
    }

    async fn fingerprint(
        &self,
        relative_path: &str,
    ) -> Result<domain::FileFingerprint, DomainError> {
        Err(DomainError::StorageError(format!(
            "fingerprint not supported for '{relative_path}'"
        )))
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        Ok(relative_base.to_string())
    }

    async fn remove_empty_directory(&self, _relative_path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn prune_directory_if_empty(&self, _relative_path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn delete_file(&self, _path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        Ok(name.to_string())
    }

    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        Ok(PathBuf::from(relative_path))
    }
}

struct MockContentReader;

#[async_trait]
impl BookContentReader for MockContentReader {
    async fn count_chapters(&self, _epub: &StoredEpub) -> Result<usize, DomainError> {
        Ok(5)
    }

    async fn locate_chapter(
        &self,
        _epub: &StoredEpub,
        page_index: usize,
    ) -> Result<ChapterLocation, DomainError> {
        Ok(ChapterLocation {
            page_index,
            total_pages: 5,
            title: Some("Chapitre 1".to_string()),
            chapter_path: "chapter1.xhtml".to_string(),
            declared_bytes: 21,
        })
    }

    async fn read_located_chapter(
        &self,
        _local_path: &Path,
        location: ChapterLocation,
    ) -> Result<EpubChapter, DomainError> {
        Ok(EpubChapter {
            page_index: location.page_index,
            total_pages: location.total_pages,
            title: location.title,
            html_content: "<p>Texte du livre</p>".to_string(),
            chapter_path: Some(location.chapter_path),
        })
    }

    async fn open_resource(
        &self,
        _epub: &StoredEpub,
        resource_path: &str,
    ) -> Result<BookResource, DomainError> {
        Err(DomainError::NotFound(format!(
            "Resource '{resource_path}' not found"
        )))
    }

    async fn table_of_contents(&self, _epub: &StoredEpub) -> Result<Vec<TocEntry>, DomainError> {
        Ok(Vec::new())
    }

    fn package_cache_usage(&self) -> PackageCacheUsage {
        PackageCacheUsage::default()
    }

    fn evict_file(&self, _file_id: Uuid) {}
}

struct MockCompressor {
    reduced_size: u64,
}

#[async_trait]
impl BookCompressor for MockCompressor {
    async fn write_compressed_copy(
        &self,
        _source: &Path,
        _destination: &Path,
    ) -> Result<u64, DomainError> {
        Ok(self.reduced_size)
    }
}

fn fingerprint(seed: char, size_bytes: u64) -> FileFingerprint {
    FileFingerprint {
        digest: ContentDigest::from_hex(seed.to_string().repeat(64)).unwrap(),
        size_bytes,
    }
}

struct CompressionStorage {
    replace_fails: bool,
    replaced: Mutex<Vec<(String, String)>>,
}

impl CompressionStorage {
    fn new(replace_fails: bool) -> Self {
        Self {
            replace_fails,
            replaced: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl FileStorage for CompressionStorage {
    async fn save_file(&self, _path: &str, _stream: ByteStream<'_>) -> Result<u64, DomainError> {
        Ok(0)
    }

    async fn save_bytes(&self, _path: &str, _data: &[u8]) -> Result<u64, DomainError> {
        Ok(0)
    }

    async fn get_file_stream(&self, _path: &str) -> Result<StaticByteStream, DomainError> {
        Ok(futures_util::stream::empty().boxed())
    }

    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError> {
        Err(DomainError::NotFound(format!(
            "File not found: {relative_path}"
        )))
    }

    async fn move_file(&self, _from: &str, _to: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn replace_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
        if self.replace_fails {
            return Err(DomainError::StorageError("rename refused".to_string()));
        }
        self.replaced
            .lock()
            .unwrap()
            .push((from.to_string(), to.to_string()));
        Ok(())
    }

    async fn delete_file(&self, _path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn fingerprint(&self, relative_path: &str) -> Result<FileFingerprint, DomainError> {
        if relative_path.starts_with("tmp/") {
            Ok(fingerprint('b', 750))
        } else {
            Ok(fingerprint('a', 1000))
        }
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        Ok(relative_base.to_string())
    }

    async fn remove_empty_directory(&self, _relative_path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    async fn prune_directory_if_empty(&self, _relative_path: &str) -> Result<(), DomainError> {
        Ok(())
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        Ok(name.to_string())
    }

    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        Ok(PathBuf::from(relative_path))
    }
}

#[tokio::test]
async fn test_read_book_chapter_not_found() {
    let repo = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(MockFileStorage);
    let reader = Arc::new(MockContentReader);
    let uc = ReadBookChapterUseCase::new(repo, storage, reader);

    let err = uc.execute(Uuid::new_v4(), 0).await.unwrap_err();
    assert!(matches!(err, DomainError::NotFound(_)));
}

#[tokio::test]
async fn test_read_book_chapter_pdf_fails_validation() {
    let repo = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(MockFileStorage);
    let reader = Arc::new(MockContentReader);
    let file_id = Uuid::new_v4();

    let pdf_file = BookFile {
        id: file_id,
        book_id: Uuid::new_v4(),
        format: BookFormat::Pdf,
        file_path: "doc.pdf".to_string(),
        size_bytes: 500,
    };
    repo.store(&pdf_file);

    let uc = ReadBookChapterUseCase::new(repo, storage, reader);
    let err = uc.execute(file_id, 0).await.unwrap_err();
    assert!(matches!(err, DomainError::ValidationError(_)));
}

#[tokio::test]
async fn test_read_book_chapter_epub_success() {
    let repo = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(MockFileStorage);
    let reader = Arc::new(MockContentReader);
    let file_id = Uuid::new_v4();

    let epub_file = BookFile {
        id: file_id,
        book_id: Uuid::new_v4(),
        format: BookFormat::Epub,
        file_path: "book.epub".to_string(),
        size_bytes: 1000,
    };
    repo.store(&epub_file);

    let uc = ReadBookChapterUseCase::new(repo, storage, reader);
    let chapter = uc.execute(file_id, 2).await.unwrap();
    assert_eq!(chapter.page_index, 2);
    assert_eq!(chapter.total_pages, 5);
    assert_eq!(chapter.title.as_deref(), Some("Chapitre 1"));
    assert_eq!(chapter.html_content, "<p>Texte du livre</p>");
}

async fn stored_epub(repo: &MockBookFileRepo) -> Uuid {
    let file_id = Uuid::new_v4();
    repo.store(&BookFile {
        id: file_id,
        book_id: Uuid::new_v4(),
        format: BookFormat::Epub,
        file_path: "library/a/b/book.epub".to_string(),
        size_bytes: 1000,
    });
    file_id
}

#[tokio::test]
async fn test_compress_book_flow() {
    let repo = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(CompressionStorage::new(false));
    let file_id = stored_epub(&repo).await;

    let uc = CompressBookUseCase::new(
        repo.clone(),
        storage.clone(),
        Arc::new(MockCompressor { reduced_size: 750 }),
    );
    let summary = uc.execute(file_id).await.unwrap();

    assert_eq!(summary.original_size_bytes, 1000);
    assert_eq!(summary.compressed_size_bytes, 750);
    assert_eq!(summary.bytes_saved, 250);
    assert_eq!(
        repo.get_by_id(file_id).await.unwrap().unwrap().size_bytes,
        750
    );
    assert_eq!(
        repo.contents.lock().unwrap().get(&file_id),
        Some(&fingerprint('b', 750))
    );
    let replaced = storage.replaced.lock().unwrap().clone();
    assert_eq!(replaced.len(), 1);
    assert!(replaced[0].0.starts_with("tmp/"));
    assert_eq!(replaced[0].1, "library/a/b/book.epub");
}

#[tokio::test]
async fn failed_replacement_restores_the_recorded_size_and_digest() {
    let repo = Arc::new(MockBookFileRepo::default());
    let file_id = stored_epub(&repo).await;

    let uc = CompressBookUseCase::new(
        repo.clone(),
        Arc::new(CompressionStorage::new(true)),
        Arc::new(MockCompressor { reduced_size: 750 }),
    );
    let outcome = uc.execute(file_id).await;

    assert!(
        matches!(outcome, Err(DomainError::StorageError(_))),
        "{outcome:?}"
    );
    assert_eq!(
        repo.get_by_id(file_id).await.unwrap().unwrap().size_bytes,
        1000
    );
    assert_eq!(
        repo.contents.lock().unwrap().get(&file_id),
        Some(&fingerprint('a', 1000))
    );
}
