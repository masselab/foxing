use application::{DownloadBookUseCase, SearchBooksUseCase, UploadBookUseCase};
use async_trait::async_trait;
use bytes::Bytes;
use domain::{
    Author, AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository,
    BookSummary, ByteStream, DomainError, ExtractedMetadata, FileStorage, MetadataExtractorService,
    StaticByteStream,
};
use futures_util::stream;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct MockAuthorRepo {
    authors: Mutex<HashMap<Uuid, Author>>,
}

#[async_trait]
impl AuthorRepository for MockAuthorRepo {
    async fn get_or_create(&self, name: &str) -> Result<Author, DomainError> {
        let mut map = self.authors.lock().unwrap();
        for author in map.values() {
            if author.name == name {
                return Ok(author.clone());
            }
        }
        let author = Author::new(name)?;
        map.insert(author.id, author.clone());
        Ok(author)
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Author>, DomainError> {
        Ok(self.authors.lock().unwrap().get(&id).cloned())
    }

    async fn list_all(&self) -> Result<Vec<Author>, DomainError> {
        Ok(self.authors.lock().unwrap().values().cloned().collect())
    }
}

#[derive(Default)]
struct MockBookRepo {
    books: Mutex<HashMap<Uuid, Book>>,
}

#[async_trait]
impl BookRepository for MockBookRepo {
    async fn insert(&self, book: &Book) -> Result<(), DomainError> {
        self.books.lock().unwrap().insert(book.id, book.clone());
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Book>, DomainError> {
        Ok(self.books.lock().unwrap().get(&id).cloned())
    }

    async fn list_summaries(&self) -> Result<Vec<BookSummary>, DomainError> {
        let map = self.books.lock().unwrap();
        let summaries = map
            .values()
            .map(|b| BookSummary {
                id: b.id,
                title: b.title.clone(),
                author_name: "Mock Author".to_string(),
                description: b.description.clone(),
                cover_path: b.cover_path.clone(),
                formats: vec![BookFormat::Epub],
                file_ids: vec![Uuid::new_v4()],
                created_at: b.created_at,
            })
            .collect();
        Ok(summaries)
    }

    async fn search(&self, query: &str) -> Result<Vec<BookSummary>, DomainError> {
        let list = self.list_summaries().await?;
        Ok(list.into_iter().filter(|b| b.title.contains(query)).collect())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        self.books.lock().unwrap().remove(&id);
        Ok(())
    }
}

#[derive(Default)]
struct MockBookFileRepo {
    files: Mutex<HashMap<Uuid, BookFile>>,
}

#[async_trait]
impl BookFileRepository for MockBookFileRepo {
    async fn insert(&self, file: &BookFile) -> Result<(), DomainError> {
        self.files.lock().unwrap().insert(file.id, file.clone());
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError> {
        Ok(self.files.lock().unwrap().get(&id).cloned())
    }

    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError> {
        let map = self.files.lock().unwrap();
        Ok(map.values().filter(|f| f.book_id == book_id).cloned().collect())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        self.files.lock().unwrap().remove(&id);
        Ok(())
    }
}

#[derive(Default)]
struct MockStorage {
    files: Mutex<HashMap<String, Vec<u8>>>,
}

#[async_trait]
impl FileStorage for MockStorage {
    async fn save_file(&self, relative_path: &str, mut stream: ByteStream<'_>) -> Result<u64, DomainError> {
        use futures_util::StreamExt;
        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| DomainError::StorageError(e.to_string()))?;
            buf.extend_from_slice(&chunk);
        }
        let len = buf.len() as u64;
        self.files.lock().unwrap().insert(relative_path.to_string(), buf);
        Ok(len)
    }

    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError> {
        self.files.lock().unwrap().insert(relative_path.to_string(), data.to_vec());
        Ok(data.len() as u64)
    }

    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError> {
        use futures_util::StreamExt;
        let data = self
            .files
            .lock()
            .unwrap()
            .get(relative_path)
            .cloned()
            .ok_or_else(|| DomainError::NotFound(relative_path.to_string()))?;

        let stream = stream::once(async move { Ok(Bytes::from(data)) }).boxed();
        Ok(stream)
    }

    async fn move_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
        let mut map = self.files.lock().unwrap();
        let data = map
            .remove(from)
            .ok_or_else(|| DomainError::NotFound(from.to_string()))?;
        map.insert(to.to_string(), data);
        Ok(())
    }

    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError> {
        self.files.lock().unwrap().remove(relative_path);
        Ok(())
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            Err(DomainError::ValidationError("Empty component".to_string()))
        } else {
            Ok(trimmed.to_string())
        }
    }

    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        Ok(PathBuf::from(relative_path))
    }
}

struct MockMetadataExtractor;

#[async_trait]
impl MetadataExtractorService for MockMetadataExtractor {
    async fn extract(&self, _format: BookFormat, _path: &Path) -> Result<ExtractedMetadata, DomainError> {
        Ok(ExtractedMetadata {
            title: "Dune".to_string(),
            author: "Frank Herbert".to_string(),
            description: Some("Science fiction masterpiece".to_string()),
            cover_image: None,
        })
    }
}

#[tokio::test]
async fn test_upload_and_download_flow() {
    let author_repo = Arc::new(MockAuthorRepo::default());
    let book_repo = Arc::new(MockBookRepo::default());
    let book_file_repo = Arc::new(MockBookFileRepo::default());
    let file_storage = Arc::new(MockStorage::default());
    let extractor = Arc::new(MockMetadataExtractor);

    let upload_uc = UploadBookUseCase::new(
        author_repo,
        book_repo.clone(),
        book_file_repo.clone(),
        file_storage.clone(),
        extractor,
    );

    let content = b"Dummy EPUB binary content";
    let stream = stream::once(async move { Ok::<_, std::io::Error>(Bytes::from_static(content)) }).boxed();

    let summary = upload_uc.execute(BookFormat::Epub, stream).await.expect("Upload success");
    assert_eq!(summary.title, "Dune");
    assert_eq!(summary.author_name, "Frank Herbert");
    assert_eq!(summary.file_ids.len(), 1);

    let download_uc = DownloadBookUseCase::new(book_file_repo, file_storage);
    let (file, mut stream) = download_uc.execute(summary.file_ids[0]).await.expect("Download success");
    assert_eq!(file.format, BookFormat::Epub);

    use futures_util::StreamExt;
    let mut downloaded_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.expect("Read chunk");
        downloaded_bytes.extend_from_slice(&chunk);
    }
    assert_eq!(downloaded_bytes, content);

    let search_uc = SearchBooksUseCase::new(book_repo);
    let results = search_uc.execute(Some("Dune".to_string())).await.expect("Search success");
    assert_eq!(results.len(), 1);
}
