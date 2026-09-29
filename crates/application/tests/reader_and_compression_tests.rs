use application::use_cases::{CompressBookUseCase, ReadBookChapterUseCase};
use async_trait::async_trait;
use domain::{
    BookCompressor, BookContentReader, BookFile, BookFileRepository, BookFormat, ByteStream,
    DomainError, EpubChapter, FileStorage, StaticByteStream,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct MockBookFileRepo {
    files: Mutex<HashMap<Uuid, BookFile>>,
}

#[async_trait]
impl BookFileRepository for MockBookFileRepo {
    async fn insert(&self, file: &BookFile) -> Result<(), DomainError> {
        let mut files = self.files.lock().unwrap();
        files.insert(file.id, file.clone());
        Ok(())
    }

    async fn update_size(&self, id: Uuid, size_bytes: u64) -> Result<(), DomainError> {
        let mut files = self.files.lock().unwrap();
        if let Some(f) = files.get_mut(&id) {
            f.size_bytes = size_bytes;
        }
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError> {
        let files = self.files.lock().unwrap();
        Ok(files.get(&id).cloned())
    }

    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError> {
        let files = self.files.lock().unwrap();
        Ok(files.values().filter(|f| f.book_id == book_id).cloned().collect())
    }

    async fn find_by_digest(&self, _digest: &domain::ContentDigest) -> Result<Option<BookFile>, DomainError> {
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

    async fn get_file_range_stream(
        &self,
        relative_path: &str,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let full = self.get_file_stream(relative_path).await?;
        let collected: Vec<u8> = full
            .map(|chunk| chunk.map(|bytes| bytes.to_vec()))
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| DomainError::StorageError(e.to_string()))?
            .concat();
        let slice = collected
            .into_iter()
            .skip(start as usize)
            .take(length as usize)
            .collect::<Vec<u8>>();
        Ok(futures_util::stream::iter(vec![Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::from(slice))]).boxed())
    }

    async fn fingerprint(&self, relative_path: &str) -> Result<domain::FileFingerprint, DomainError> {
        Err(DomainError::StorageError(format!("fingerprint not supported for '{relative_path}'")))
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        Ok(relative_base.to_string())
    }

    async fn remove_empty_directory(&self, _relative_path: &str) -> Result<(), DomainError> {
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
    async fn read_chapter(
        &self,
        _local_path: &Path,
        page_index: usize,
    ) -> Result<EpubChapter, DomainError> {
        Ok(EpubChapter {
            page_index,
            total_pages: 5,
            title: Some("Chapitre 1".to_string()),
            html_content: "<p>Texte du livre</p>".to_string(),
            chapter_path: Some("chapter1.xhtml".to_string()),
        })
    }

    async fn read_resource(
        &self,
        _local_path: &Path,
        _resource_path: &str,
    ) -> Result<(Vec<u8>, String), DomainError> {
        Ok((b"fake_image_bytes".to_vec(), "image/jpeg".to_string()))
    }
}

struct MockCompressor {
    reduced_size: u64,
}

#[async_trait]
impl BookCompressor for MockCompressor {
    async fn compress_book(&self, _local_path: &Path) -> Result<(u64, u64), DomainError> {
        Ok((1000, self.reduced_size))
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
    repo.insert(&pdf_file).await.unwrap();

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
    repo.insert(&epub_file).await.unwrap();

    let uc = ReadBookChapterUseCase::new(repo, storage, reader);
    let chapter = uc.execute(file_id, 2).await.unwrap();
    assert_eq!(chapter.page_index, 2);
    assert_eq!(chapter.total_pages, 5);
    assert_eq!(chapter.title.as_deref(), Some("Chapitre 1"));
    assert_eq!(chapter.html_content, "<p>Texte du livre</p>");
}

#[tokio::test]
async fn test_compress_book_flow() {
    let repo = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(MockFileStorage);
    let compressor = Arc::new(MockCompressor { reduced_size: 750 });
    let file_id = Uuid::new_v4();

    let epub_file = BookFile {
        id: file_id,
        book_id: Uuid::new_v4(),
        format: BookFormat::Epub,
        file_path: "book.epub".to_string(),
        size_bytes: 1000,
    };
    repo.insert(&epub_file).await.unwrap();

    let uc = CompressBookUseCase::new(repo.clone(), storage, compressor);
    let summary = uc.execute(file_id).await.unwrap();

    assert_eq!(summary.original_size_bytes, 1000);
    assert_eq!(summary.compressed_size_bytes, 750);
    assert_eq!(summary.bytes_saved, 250);

    let updated_file = repo.get_by_id(file_id).await.unwrap().unwrap();
    assert_eq!(updated_file.size_bytes, 750);
}
