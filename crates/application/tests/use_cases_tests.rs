use application::{
    BookMetadataEdit, CreateDeviceUseCase, DeleteDeviceUseCase, DownloadBookUseCase,
    GetBookCoverUseCase, GetSmtpConfigUseCase, ImportCalibreUseCase, ListDevicesUseCase,
    SaveSmtpConfigInput, SaveSmtpConfigUseCase, SearchBooksUseCase, SmtpPasswordInput,
    TestSmtpConnectionUseCase, UploadBookUseCase,
};
use async_trait::async_trait;
use bytes::Bytes;
use domain::{
    Author, AuthorRepository, Book, BookFile, BookFileRepository, BookFilter, BookFormat, BookPage,
    BookRegistration, BookRepository, BookSortOrder, BookSummary, ByteStream, Classification,
    ContentDigest, Contributor, ContributorList, Device, DeviceKind, DeviceRepository, DomainError,
    ExtractedContributor, ExtractedCover, ExtractedMetadata, ExtractedSeries, FileFingerprint,
    FileStorage, LibraryUnitOfWork, MessageLocale, MetadataExtractorService, PageRequest,
    Publication, RegisteredBook, Series, SeriesEntry, SmtpConfig, SmtpConfigRepository,
    SmtpEncryption, SmtpTester, StaticByteStream, StoredFile, Tag,
};
use futures_util::stream;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct MockAuthorRepo {
    authors: Mutex<HashMap<Uuid, Author>>,
    fail_on_get_or_create: Mutex<bool>,
}

#[async_trait]
impl AuthorRepository for MockAuthorRepo {
    async fn get_or_create(&self, name: &str) -> Result<Author, DomainError> {
        if *self.fail_on_get_or_create.lock().unwrap() {
            return Err(DomainError::RepositoryError(
                "Simulated author repository failure".to_string(),
            ));
        }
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

    async fn find_by_name(&self, name: &str) -> Result<Option<Author>, DomainError> {
        Ok(self
            .authors
            .lock()
            .unwrap()
            .values()
            .find(|a| a.name == name)
            .cloned())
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
    fail_on_insert: Mutex<bool>,
}

#[async_trait]
impl BookRepository for MockBookRepo {
    async fn insert(&self, book: &Book) -> Result<(), DomainError> {
        if *self.fail_on_insert.lock().unwrap() {
            return Err(DomainError::RepositoryError(
                "Simulated book repository insert failure".to_string(),
            ));
        }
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
                contributors: b.contributors.clone(),
                series: b.series.clone(),
                tags: b.tags.clone(),
                publication: b.publication.clone(),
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
        Ok(list
            .into_iter()
            .filter(|b| b.title.contains(query))
            .collect())
    }

    async fn search_with_filter(
        &self,
        filter: &BookFilter,
        sort: BookSortOrder,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let mut list = self.list_summaries().await?;
        if let Some(series) = &filter.series {
            list.retain(|b| b.series.as_ref().is_some_and(|e| &e.series.name == series));
        }
        if let Some(tag) = &filter.tag {
            list.retain(|b| b.tags.iter().any(|t| &t.name == tag));
        }
        if let Some(q) = filter.text.as_deref().filter(|s| !s.trim().is_empty()) {
            list.retain(|b| {
                b.title.to_lowercase().contains(&q.to_lowercase())
                    || b.byline().to_lowercase().contains(&q.to_lowercase())
            });
        }
        if let Some(fmt) = filter.format {
            list.retain(|b| b.formats.contains(&fmt));
        }
        match sort {
            BookSortOrder::Recent => list.sort_by_key(|b| std::cmp::Reverse(b.created_at)),
            BookSortOrder::TitleAsc => list.sort_by(|a, b| a.title.cmp(&b.title)),
            BookSortOrder::TitleDesc => list.sort_by(|a, b| b.title.cmp(&a.title)),
            BookSortOrder::AuthorAsc => list.sort_by_key(|b| b.byline()),
            BookSortOrder::SeriesIndex => list.sort_by(|a, b| {
                let index = |s: &BookSummary| s.series.as_ref().map(|e| e.index.value());
                index(a).partial_cmp(&index(b)).unwrap()
            }),
        }
        Ok(list)
    }

    async fn search_page(
        &self,
        filter: &BookFilter,
        sort: BookSortOrder,
        page: PageRequest,
    ) -> Result<BookPage, DomainError> {
        let all = self.search_with_filter(filter, sort).await?;
        let items = all
            .iter()
            .skip(page.offset() as usize)
            .take(page.per_page() as usize)
            .cloned()
            .collect();
        Ok(BookPage {
            items,
            total: all.len() as u64,
            page: page.page(),
            per_page: page.per_page(),
        })
    }

    async fn find_summary_by_file_id(
        &self,
        file_id: Uuid,
    ) -> Result<Option<BookSummary>, DomainError> {
        let all = self.list_summaries().await?;
        Ok(all
            .into_iter()
            .find(|summary| summary.file_ids.contains(&file_id)))
    }

    async fn update(&self, book: &Book) -> Result<(), DomainError> {
        self.books.lock().unwrap().insert(book.id, book.clone());
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        self.books.lock().unwrap().remove(&id);
        Ok(())
    }

    async fn find_by_title_and_byline(
        &self,
        title: &str,
        byline: &str,
    ) -> Result<Option<Book>, DomainError> {
        let map = self.books.lock().unwrap();
        let book = map
            .values()
            .find(|b| {
                b.title.eq_ignore_ascii_case(title.trim())
                    && b.byline().eq_ignore_ascii_case(byline)
            })
            .cloned();
        Ok(book)
    }
}

#[derive(Default)]
struct MockBookFileRepo {
    files: Mutex<HashMap<Uuid, BookFile>>,
    digests: Mutex<HashMap<String, Uuid>>,
}

impl MockBookFileRepo {
    fn store(&self, file: &BookFile) {
        self.files.lock().unwrap().insert(file.id, file.clone());
    }
}

#[async_trait]
impl BookFileRepository for MockBookFileRepo {
    async fn get_by_id(&self, id: Uuid) -> Result<Option<BookFile>, DomainError> {
        Ok(self.files.lock().unwrap().get(&id).cloned())
    }

    async fn get_by_book_id(&self, book_id: Uuid) -> Result<Vec<BookFile>, DomainError> {
        let map = self.files.lock().unwrap();
        Ok(map
            .values()
            .filter(|f| f.book_id == book_id)
            .cloned()
            .collect())
    }

    async fn find_by_digest(
        &self,
        digest: &ContentDigest,
    ) -> Result<Option<BookFile>, DomainError> {
        let file_id = self.digests.lock().unwrap().get(digest.as_str()).copied();
        Ok(file_id.and_then(|id| self.files.lock().unwrap().get(&id).cloned()))
    }

    async fn content_digest(&self, _id: Uuid) -> Result<Option<ContentDigest>, DomainError> {
        Ok(None)
    }

    async fn update_content(&self, id: Uuid, content: &FileFingerprint) -> Result<(), DomainError> {
        let mut map = self.files.lock().unwrap();
        if let Some(f) = map.get_mut(&id) {
            f.size_bytes = content.size_bytes;
        }
        self.digests
            .lock()
            .unwrap()
            .insert(content.digest.as_str().to_string(), id);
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

    async fn delete(&self, id: Uuid) -> Result<(), DomainError> {
        self.files.lock().unwrap().remove(&id);
        Ok(())
    }
}

struct MemoryFile(Vec<u8>);

#[async_trait]
impl StoredFile for MemoryFile {
    fn size_bytes(&self) -> u64 {
        self.0.len() as u64
    }

    async fn into_stream(
        self: Box<Self>,
        start: u64,
        length: u64,
    ) -> Result<StaticByteStream, DomainError> {
        let slice = self.0[start as usize..(start + length) as usize].to_vec();
        Ok(stream::iter(vec![Ok::<Bytes, std::io::Error>(Bytes::from(slice))]).boxed())
    }
}

#[derive(Default)]
struct MockStorage {
    files: Mutex<HashMap<String, Vec<u8>>>,
    directories: Mutex<std::collections::HashSet<String>>,
}

#[async_trait]
impl FileStorage for MockStorage {
    async fn save_file(
        &self,
        relative_path: &str,
        mut stream: ByteStream<'_>,
    ) -> Result<u64, DomainError> {
        let mut buf = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| DomainError::StorageError(e.to_string()))?;
            buf.extend_from_slice(&chunk);
        }
        let len = buf.len() as u64;
        self.files
            .lock()
            .unwrap()
            .insert(relative_path.to_string(), buf);
        Ok(len)
    }

    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError> {
        self.files
            .lock()
            .unwrap()
            .insert(relative_path.to_string(), data.to_vec());
        Ok(data.len() as u64)
    }

    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError> {
        let data = self
            .files
            .lock()
            .unwrap()
            .get(relative_path)
            .cloned()
            .ok_or_else(|| DomainError::NotFound(format!("File not found: {relative_path}")))?;

        let stream: StaticByteStream =
            stream::iter(vec![Ok::<Bytes, std::io::Error>(Bytes::from(data))]).boxed();
        Ok(stream)
    }

    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError> {
        let data = self
            .files
            .lock()
            .unwrap()
            .get(relative_path)
            .cloned()
            .ok_or_else(|| DomainError::NotFound(format!("File not found: {relative_path}")))?;
        Ok(Box::new(MemoryFile(data)))
    }

    async fn move_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
        let mut map = self.files.lock().unwrap();
        let data = map
            .remove(from)
            .ok_or_else(|| DomainError::NotFound(from.to_string()))?;
        map.insert(to.to_string(), data);
        Ok(())
    }

    async fn replace_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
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

    async fn fingerprint(&self, relative_path: &str) -> Result<FileFingerprint, DomainError> {
        use std::hash::{Hash, Hasher};
        let data = self
            .files
            .lock()
            .unwrap()
            .get(relative_path)
            .cloned()
            .ok_or_else(|| DomainError::NotFound(relative_path.to_string()))?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        data.hash(&mut hasher);
        Ok(FileFingerprint {
            digest: ContentDigest::from_hex(format!("{:064x}", hasher.finish()))?,
            size_bytes: data.len() as u64,
        })
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        let mut directories = self.directories.lock().unwrap();
        let mut attempt = 1;
        loop {
            let candidate = if attempt == 1 {
                relative_base.to_string()
            } else {
                format!("{relative_base} ({attempt})")
            };
            if directories.insert(candidate.clone()) {
                return Ok(candidate);
            }
            attempt += 1;
        }
    }

    async fn remove_empty_directory(&self, relative_path: &str) -> Result<(), DomainError> {
        self.directories.lock().unwrap().remove(relative_path);
        Ok(())
    }

    async fn prune_directory_if_empty(&self, _relative_path: &str) -> Result<(), DomainError> {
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

struct MockMetadataExtractor {
    cover: Option<ExtractedCover>,
}

impl MockMetadataExtractor {
    fn new(cover: Option<ExtractedCover>) -> Self {
        Self { cover }
    }
}

#[async_trait]
impl MetadataExtractorService for MockMetadataExtractor {
    async fn extract(
        &self,
        _format: BookFormat,
        _path: &Path,
    ) -> Result<ExtractedMetadata, DomainError> {
        Ok(ExtractedMetadata {
            title: "Dune".to_string(),
            contributors: vec![ExtractedContributor::author("Frank Herbert")],
            series: Some(ExtractedSeries {
                name: "Dune".to_string(),
                index: None,
            }),
            tags: vec!["SF".to_string(), "sf".to_string(), "Classique".to_string()],
            title_sort: Some("Dune (roman)".to_string()),
            publisher: Some("Robert Laffont".to_string()),
            published: Some("1970-05-01T00:00:00Z".to_string()),
            languages: vec!["fr-FR".to_string(), "fra".to_string(), "en".to_string()],
            identifiers: vec![("isbn".to_string(), "0-441-01359-7".to_string())],
            description: Some("Science fiction masterpiece".to_string()),
            cover_image: self.cover.clone(),
        })
    }
}

fn classified(classification: &Classification) -> (Option<SeriesEntry>, Vec<Tag>) {
    let series = classification.series.as_ref().map(|placement| SeriesEntry {
        series: Series {
            id: Uuid::new_v4(),
            name: placement.name.clone(),
            sort_name: placement.name.clone(),
        },
        index: placement.index,
    });
    let tags = classification
        .tags
        .items()
        .iter()
        .map(|name| Tag {
            id: Uuid::new_v4(),
            name: name.clone(),
        })
        .collect();
    (series, tags)
}

struct MockCatalog {
    authors: Arc<MockAuthorRepo>,
    books: Arc<MockBookRepo>,
    files: Arc<MockBookFileRepo>,
    fail_on_register: Mutex<bool>,
}

impl MockCatalog {
    fn new(
        authors: Arc<MockAuthorRepo>,
        books: Arc<MockBookRepo>,
        files: Arc<MockBookFileRepo>,
    ) -> Self {
        Self {
            authors,
            books,
            files,
            fail_on_register: Mutex::new(false),
        }
    }
}

impl MockCatalog {
    async fn resolve(
        &self,
        contributors: &ContributorList,
    ) -> Result<Vec<Contributor>, DomainError> {
        let mut resolved = Vec::new();
        for contributor in contributors.items() {
            resolved.push(Contributor {
                author: self.authors.get_or_create(&contributor.name).await?,
                role: contributor.role,
            });
        }
        Ok(resolved)
    }
}

#[async_trait]
impl LibraryUnitOfWork for MockCatalog {
    async fn register_book(
        &self,
        registration: BookRegistration,
    ) -> Result<RegisteredBook, DomainError> {
        if *self.fail_on_register.lock().unwrap() {
            return Err(DomainError::RepositoryError(
                "Simulated catalog transaction failure".to_string(),
            ));
        }
        let contributors = self.resolve(&registration.contributors).await?;
        let mut book = Book::new(
            registration.title,
            contributors,
            registration.description,
            registration.cover_path,
        )?;
        (book.series, book.tags) = classified(&registration.classification);
        book.sort_title_as(registration.title_sort.as_deref())?;
        book.publication = registration.publication;
        self.books.insert(&book).await?;
        let mut files = Vec::new();
        for new_file in registration.files {
            let file = BookFile::new(
                book.id,
                new_file.format,
                new_file.file_path,
                new_file.size_bytes,
            )?;
            self.files.store(&file);
            self.files
                .digests
                .lock()
                .unwrap()
                .insert(new_file.digest.as_str().to_string(), file.id);
            files.push(file);
        }
        Ok(RegisteredBook { book, files })
    }

    async fn revise_book(
        &self,
        mut book: Book,
        contributors: ContributorList,
        classification: Classification,
    ) -> Result<Book, DomainError> {
        let contributors = self.resolve(&contributors).await?;
        book.replace_contributors(contributors)?;
        (book.series, book.tags) = classified(&classification);
        self.books.update(&book).await?;
        Ok(book)
    }

    async fn delete_book(&self, book_id: Uuid) -> Result<domain::DeletedBook, DomainError> {
        if *self.fail_on_register.lock().unwrap() {
            return Err(DomainError::RepositoryError(
                "Simulated catalog transaction failure".to_string(),
            ));
        }
        let book = self
            .books
            .books
            .lock()
            .unwrap()
            .remove(&book_id)
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;
        let mut files_map = self.files.files.lock().unwrap();
        let removed_files: Vec<BookFile> = files_map
            .values()
            .filter(|file| file.book_id == book_id)
            .cloned()
            .collect();
        for file in &removed_files {
            files_map.remove(&file.id);
        }
        for contributor in &book.contributors {
            let author_still_used = self.books.books.lock().unwrap().values().any(|remaining| {
                remaining
                    .contributors
                    .iter()
                    .any(|kept| kept.author.id == contributor.author.id)
            });
            if !author_still_used {
                self.authors
                    .authors
                    .lock()
                    .unwrap()
                    .remove(&contributor.author.id);
            }
        }
        Ok(domain::DeletedBook {
            book_id,
            cover_path: book.cover_path,
            file_paths: removed_files
                .iter()
                .map(|file| file.file_path.clone())
                .collect(),
            file_ids: removed_files.iter().map(|file| file.id).collect(),
        })
    }
}

struct UploadFixture {
    use_case: UploadBookUseCase,
    catalog: Arc<MockCatalog>,
    books: Arc<MockBookRepo>,
    files: Arc<MockBookFileRepo>,
    storage: Arc<MockStorage>,
}

fn upload_fixture(cover: Option<ExtractedCover>) -> UploadFixture {
    let authors = Arc::new(MockAuthorRepo::default());
    let books = Arc::new(MockBookRepo::default());
    let files = Arc::new(MockBookFileRepo::default());
    let storage = Arc::new(MockStorage::default());
    let catalog = Arc::new(MockCatalog::new(authors, books.clone(), files.clone()));
    let use_case = UploadBookUseCase::new(
        catalog.clone(),
        files.clone(),
        storage.clone(),
        Arc::new(MockMetadataExtractor::new(cover)),
    );
    UploadFixture {
        use_case,
        catalog,
        books,
        files,
        storage,
    }
}

fn byte_stream(content: &'static [u8]) -> ByteStream<'static> {
    stream::once(async move { Ok::<_, std::io::Error>(Bytes::from_static(content)) }).boxed()
}

fn assert_storage_clean(storage: &MockStorage) {
    assert!(
        storage.files.lock().unwrap().is_empty(),
        "files left behind"
    );
    assert!(
        storage.directories.lock().unwrap().is_empty(),
        "directories left behind"
    );
}

#[tokio::test]
async fn test_upload_and_download_flow() {
    let fixture = upload_fixture(None);
    let content = b"Dummy EPUB binary content";

    let summary = fixture
        .use_case
        .execute(BookFormat::Epub, byte_stream(content))
        .await
        .expect("Upload success");
    assert_eq!(summary.title, "Dune");
    assert_eq!(summary.byline(), "Frank Herbert");
    assert_eq!(summary.file_ids.len(), 1);
    let publication = &summary.publication;
    assert_eq!(publication.publisher.as_deref(), Some("Robert Laffont"));
    assert_eq!(
        publication.published.as_ref().map(|date| date.as_str()),
        Some("1970-05-01")
    );
    let codes: Vec<&str> = publication.languages.iter().map(|l| l.code()).collect();
    assert_eq!(codes, ["fra", "eng"]);
    assert_eq!(publication.isbn(), Some("9780441013593"));
    let stored = fixture.books.get_by_id(summary.id).await.unwrap().unwrap();
    assert_eq!(stored.title_sort, "Dune (roman)");

    let download_uc = DownloadBookUseCase::new(fixture.files.clone(), fixture.storage.clone());
    let opened = download_uc
        .open(summary.file_ids[0])
        .await
        .expect("Download success");
    assert_eq!(opened.size_bytes(), content.len() as u64);
    let file = opened.book_file.clone();
    let mut stream = opened.stream_all().await.expect("Open download stream");
    assert_eq!(file.format, BookFormat::Epub);
    assert_eq!(file.file_path, "library/Frank Herbert/Dune/Dune.epub");
    assert_eq!(file.size_bytes, content.len() as u64);

    let mut downloaded_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        downloaded_bytes.extend_from_slice(&chunk.expect("Read chunk"));
    }
    assert_eq!(downloaded_bytes, content);

    let search_uc = SearchBooksUseCase::new(fixture.books.clone());
    let results = search_uc
        .execute(&BookFilter::text(Some("Dune")), None)
        .await
        .expect("Search success");
    assert_eq!(results.len(), 1);
}

#[tokio::test]
async fn test_upload_empty_file_fails_validation_and_cleans_up() {
    let fixture = upload_fixture(None);
    let empty_stream = stream::empty::<Result<Bytes, std::io::Error>>().boxed();
    let result = fixture
        .use_case
        .execute(BookFormat::Epub, empty_stream)
        .await;

    match result {
        Err(DomainError::ValidationError(msg)) => assert!(msg.contains("empty")),
        other => panic!("Expected ValidationError, got {other:?}"),
    }
    assert_storage_clean(&fixture.storage);
}

#[tokio::test]
async fn test_upload_stream_error_cleans_up_storage() {
    let fixture = upload_fixture(None);
    let error_stream = stream::once(async {
        Err::<Bytes, std::io::Error>(std::io::Error::other("Simulated network stream abort"))
    })
    .boxed();

    let result = fixture
        .use_case
        .execute(BookFormat::Epub, error_stream)
        .await;

    match result {
        Err(DomainError::StorageError(msg)) => {
            assert!(msg.contains("Simulated network stream abort"))
        }
        other => panic!("Expected StorageError, got {other:?}"),
    }
    assert_storage_clean(&fixture.storage);
}

#[tokio::test]
async fn test_upload_rolls_back_every_staged_file_when_the_catalog_transaction_fails() {
    let fixture = upload_fixture(Some(ExtractedCover {
        data: b"Cover image JPEG bytes".to_vec(),
        mime_type: "image/jpeg".to_string(),
        extension: "jpg".to_string(),
    }));
    *fixture.catalog.fail_on_register.lock().unwrap() = true;

    let result = fixture
        .use_case
        .execute(
            BookFormat::Epub,
            byte_stream(b"Valid content that will fail in the catalog"),
        )
        .await;

    match result {
        Err(DomainError::RepositoryError(msg)) => {
            assert!(msg.contains("Simulated catalog transaction failure"))
        }
        other => panic!("Expected RepositoryError, got {other:?}"),
    }
    assert_storage_clean(&fixture.storage);
    assert!(fixture.books.books.lock().unwrap().is_empty());
    assert!(fixture.files.files.lock().unwrap().is_empty());
}

#[tokio::test]
async fn test_upload_of_identical_content_is_rejected_without_leftovers() {
    let fixture = upload_fixture(None);
    fixture
        .use_case
        .execute(BookFormat::Epub, byte_stream(b"same bytes"))
        .await
        .unwrap();
    let files_after_first = fixture.storage.files.lock().unwrap().len();

    let duplicate = fixture
        .use_case
        .execute(BookFormat::Epub, byte_stream(b"same bytes"))
        .await;

    assert!(
        matches!(duplicate, Err(DomainError::Conflict(_))),
        "{duplicate:?}"
    );
    assert_eq!(
        fixture.storage.files.lock().unwrap().len(),
        files_after_first
    );
    assert_eq!(fixture.books.books.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn test_same_title_with_different_content_gets_its_own_directory() {
    let fixture = upload_fixture(None);
    let first = fixture
        .use_case
        .execute(BookFormat::Epub, byte_stream(b"first edition"))
        .await
        .unwrap();
    let second = fixture
        .use_case
        .execute(BookFormat::Epub, byte_stream(b"second edition"))
        .await
        .unwrap();

    let first_path = fixture.files.files.lock().unwrap()[&first.file_ids[0]]
        .file_path
        .clone();
    let second_path = fixture.files.files.lock().unwrap()[&second.file_ids[0]]
        .file_path
        .clone();
    assert_eq!(first_path, "library/Frank Herbert/Dune/Dune.epub");
    assert_eq!(second_path, "library/Frank Herbert/Dune (2)/Dune.epub");
}

#[tokio::test]
async fn test_download_nonexistent_file_returns_not_found() {
    let book_file_repo = Arc::new(MockBookFileRepo::default());
    let file_storage = Arc::new(MockStorage::default());
    let download_uc = DownloadBookUseCase::new(book_file_repo, file_storage);

    let random_id = Uuid::new_v4();
    let result = download_uc.open(random_id).await;

    match result {
        Err(DomainError::NotFound(msg)) => {
            assert!(msg.contains(&random_id.to_string()));
        }
        Err(e) => panic!("Expected NotFound, got {e:?}"),
        Ok(_) => panic!("Expected NotFound, got Ok"),
    }
}

#[tokio::test]
async fn test_download_file_missing_from_storage_returns_not_found() {
    let book_file_repo = Arc::new(MockBookFileRepo::default());
    let file_storage = Arc::new(MockStorage::default());
    let download_uc = DownloadBookUseCase::new(book_file_repo.clone(), file_storage);

    let book_file = BookFile::new(
        Uuid::new_v4(),
        BookFormat::Epub,
        "library/missing/book.epub".to_string(),
        100,
    )
    .unwrap();
    book_file_repo.store(&book_file);

    let result = download_uc.open(book_file.id).await;

    match result {
        Err(DomainError::NotFound(msg)) => {
            assert!(msg.contains("library/missing/book.epub"));
        }
        Err(e) => panic!("Expected NotFound, got {e:?}"),
        Ok(_) => panic!("Expected NotFound, got Ok"),
    }
}

#[tokio::test]
async fn test_search_books_query_variations() {
    let book_repo = Arc::new(MockBookRepo::default());
    let authors = vec![Contributor::author(Author::new("Frank Herbert").unwrap())];

    let book1 = Book::new("Dune", authors.clone(), None, None).unwrap();
    let book2 = Book::new("Dune Messiah", authors.clone(), None, None).unwrap();
    let book3 = Book::new("Foundation", authors.clone(), None, None).unwrap();

    book_repo.insert(&book1).await.unwrap();
    book_repo.insert(&book2).await.unwrap();
    book_repo.insert(&book3).await.unwrap();

    let search_uc = SearchBooksUseCase::new(book_repo);

    let all_books = search_uc
        .execute(&BookFilter::default(), None)
        .await
        .expect("List all");
    assert_eq!(all_books.len(), 3);

    let whitespace_query = search_uc
        .execute(&BookFilter::text(Some("   ")), None)
        .await
        .expect("List all on whitespace");
    assert_eq!(whitespace_query.len(), 3);

    let filtered = search_uc
        .execute(&BookFilter::text(Some("Messiah")), None)
        .await
        .expect("Search filtered");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].title, "Dune Messiah");

    let no_match = search_uc
        .execute(&BookFilter::text(Some("Hyperion")), None)
        .await
        .expect("Search no match");
    assert!(no_match.is_empty());

    let sorted_desc = search_uc
        .execute(&BookFilter::default(), Some(BookSortOrder::TitleDesc))
        .await
        .expect("Search sorted desc");
    assert_eq!(sorted_desc[0].title, "Foundation");

    let filtered_format = search_uc
        .execute(
            &BookFilter {
                format: Some(BookFormat::Epub),
                ..BookFilter::default()
            },
            None,
        )
        .await
        .expect("Filter format");
    assert_eq!(filtered_format.len(), 3);
}

#[tokio::test]
async fn test_get_book_cover_use_case_success_and_errors() {
    let book_repo = Arc::new(MockBookRepo::default());
    let file_storage = Arc::new(MockStorage::default());
    let cover_uc = GetBookCoverUseCase::new(book_repo.clone(), file_storage.clone());

    let authors = vec![Contributor::author(Author::new("Frank Herbert").unwrap())];
    let cover_rel_path = "library/author/title/cover.jpg";
    let cover_data = b"Binary JPEG cover image content";
    file_storage
        .save_bytes(cover_rel_path, cover_data)
        .await
        .unwrap();

    let book_with_cover = Book::new(
        "Book With Cover",
        authors.clone(),
        None,
        Some(cover_rel_path.to_string()),
    )
    .unwrap();
    book_repo.insert(&book_with_cover).await.unwrap();

    let (path, mut stream) = cover_uc
        .execute(book_with_cover.id)
        .await
        .expect("Cover found");
    assert_eq!(path, cover_rel_path);

    let mut stream_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.expect("Read chunk");
        stream_bytes.extend_from_slice(&chunk);
    }
    assert_eq!(stream_bytes, cover_data);

    let nonexistent_id = Uuid::new_v4();
    match cover_uc.execute(nonexistent_id).await {
        Err(DomainError::NotFound(msg)) => {
            assert!(msg.contains(&nonexistent_id.to_string()));
        }
        Err(e) => panic!("Expected NotFound for nonexistent book, got {e:?}"),
        Ok(_) => panic!("Expected NotFound for nonexistent book, got Ok"),
    }

    let book_without_cover = Book::new("Book Without Cover", authors.clone(), None, None).unwrap();
    book_repo.insert(&book_without_cover).await.unwrap();
    match cover_uc.execute(book_without_cover.id).await {
        Err(DomainError::NotFound(msg)) => {
            assert!(msg.contains("no cover image"));
        }
        Err(e) => panic!("Expected NotFound for book with no cover, got {e:?}"),
        Ok(_) => panic!("Expected NotFound for book with no cover, got Ok"),
    }

    let book_with_missing_storage_cover = Book::new(
        "Book Missing Cover",
        authors.clone(),
        None,
        Some("library/ghost/cover.png".to_string()),
    )
    .unwrap();
    book_repo
        .insert(&book_with_missing_storage_cover)
        .await
        .unwrap();
    match cover_uc.execute(book_with_missing_storage_cover.id).await {
        Err(DomainError::NotFound(msg)) => {
            assert!(msg.contains("library/ghost/cover.png"));
        }
        Err(e) => panic!("Expected NotFound for missing cover file, got {e:?}"),
        Ok(_) => panic!("Expected NotFound for missing cover file, got Ok"),
    }
}

#[tokio::test]
async fn test_update_book_metadata_use_case() {
    let author_repo = Arc::new(MockAuthorRepo::default());
    let book_repo = Arc::new(MockBookRepo::default());

    let author = author_repo.get_or_create("Initial Author").await.unwrap();
    let book = Book::new(
        "Initial Title",
        vec![Contributor::author(author.clone())],
        Some("Initial Desc".to_string()),
        None,
    )
    .unwrap();
    book_repo.insert(&book).await.unwrap();

    let catalog = Arc::new(MockCatalog::new(
        author_repo.clone(),
        book_repo.clone(),
        Arc::new(MockBookFileRepo::default()),
    ));
    let uc = application::use_cases::UpdateBookMetadataUseCase::new(catalog, book_repo.clone());

    let updated = uc
        .execute(
            book.id,
            BookMetadataEdit {
                title: "Updated Title".to_string(),
                authors: "New Author".to_string(),
                description: Some("Updated Desc".to_string()),
                series: Some("Dune".to_string()),
                series_index: Some("2,5".to_string()),
                tags: "SF, , Classique, sf".to_string(),
                ..BookMetadataEdit::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(updated.title, "Updated Title");
    assert_eq!(updated.description, Some("Updated Desc".to_string()));
    let series = updated.series.as_ref().expect("series kept");
    assert_eq!(series.series.name, "Dune");
    assert_eq!(series.index.value(), 2.5);
    assert_eq!(
        updated
            .tags
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["SF", "Classique"]
    );

    let updated_author = author_repo
        .get_by_id(updated.contributors[0].author.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated_author.name, "New Author");

    let persisted = book_repo.get_by_id(book.id).await.unwrap().unwrap();
    assert_eq!(persisted.title, "Updated Title");

    let empty_title_res = uc
        .execute(
            book.id,
            BookMetadataEdit {
                title: "   ".to_string(),
                authors: "Never Created Author".to_string(),
                description: None,
                series: None,
                series_index: None,
                tags: String::new(),
                ..BookMetadataEdit::default()
            },
        )
        .await;
    assert!(matches!(empty_title_res, Err(DomainError::InvalidInput(_))));
    assert!(author_repo
        .find_by_name("Never Created Author")
        .await
        .unwrap()
        .is_none());

    let empty_author_res = uc
        .execute(
            book.id,
            BookMetadataEdit {
                title: "Valid Title".to_string(),
                authors: "  ".to_string(),
                description: None,
                series: None,
                series_index: None,
                tags: String::new(),
                ..BookMetadataEdit::default()
            },
        )
        .await;
    assert!(matches!(
        empty_author_res,
        Err(DomainError::InvalidInput(_))
    ));
    assert_eq!(
        book_repo.get_by_id(book.id).await.unwrap().unwrap().title,
        "Updated Title"
    );

    let not_found_res = uc
        .execute(
            Uuid::new_v4(),
            BookMetadataEdit {
                title: "Title".to_string(),
                authors: "Author".to_string(),
                description: None,
                series: None,
                series_index: None,
                tags: String::new(),
                ..BookMetadataEdit::default()
            },
        )
        .await;
    assert!(matches!(not_found_res, Err(DomainError::NotFound(_))));
}

#[derive(Default)]
struct MockDeviceRepo {
    devices: Mutex<HashMap<Uuid, Device>>,
}

#[async_trait]
impl DeviceRepository for MockDeviceRepo {
    async fn list_all(&self) -> Result<Vec<Device>, DomainError> {
        let mut list: Vec<Device> = self.devices.lock().unwrap().values().cloned().collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Device>, DomainError> {
        Ok(self.devices.lock().unwrap().get(&id).cloned())
    }

    async fn insert(&self, device: &Device) -> Result<(), DomainError> {
        self.devices
            .lock()
            .unwrap()
            .insert(device.id, device.clone());
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> Result<bool, DomainError> {
        Ok(self.devices.lock().unwrap().remove(&id).is_some())
    }
}

#[tokio::test]
async fn test_manage_devices_use_cases() {
    let repo = Arc::new(MockDeviceRepo::default());
    let list_uc = ListDevicesUseCase::new(repo.clone());
    let create_uc = CreateDeviceUseCase::new(repo.clone());
    let delete_uc = DeleteDeviceUseCase::new(repo.clone());

    let initial = list_uc.execute().await.unwrap();
    assert!(initial.is_empty());

    let empty_name = create_uc
        .execute("", "test@kindle.com", DeviceKind::Kindle)
        .await;
    assert!(matches!(empty_name, Err(DomainError::InvalidInput(_))));

    let invalid_email = create_uc
        .execute("My Kindle", "notanemail", DeviceKind::Kindle)
        .await;
    assert!(matches!(invalid_email, Err(DomainError::InvalidInput(_))));

    let no_dot_email = create_uc
        .execute("My Kindle", "test@kindle", DeviceKind::Kindle)
        .await;
    assert!(matches!(no_dot_email, Err(DomainError::InvalidInput(_))));

    let device1 = create_uc
        .execute(
            "Kindle Paperwhite",
            "camille@kindle.com",
            DeviceKind::Kindle,
        )
        .await
        .unwrap();
    assert_eq!(device1.name, "Kindle Paperwhite");
    assert_eq!(device1.kind, DeviceKind::Kindle);

    let device2 = create_uc
        .execute("Kobo Clara", "marie@kobo.com", DeviceKind::Kobo)
        .await
        .unwrap();
    assert_eq!(device2.name, "Kobo Clara");

    let list = list_uc.execute().await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "Kindle Paperwhite");
    assert_eq!(list[1].name, "Kobo Clara");

    let deleted = delete_uc.execute(device1.id).await.unwrap();
    assert!(deleted);

    let list_after = list_uc.execute().await.unwrap();
    assert_eq!(list_after.len(), 1);
    assert_eq!(list_after[0].id, device2.id);

    let deleted_again = delete_uc.execute(device1.id).await.unwrap();
    assert!(!deleted_again);
}

#[derive(Default)]
struct MockSmtpConfigRepo {
    config: Mutex<Option<SmtpConfig>>,
}

#[async_trait]
impl SmtpConfigRepository for MockSmtpConfigRepo {
    async fn get_config(&self) -> Result<Option<SmtpConfig>, DomainError> {
        Ok(self.config.lock().unwrap().clone())
    }

    async fn save_config(&self, config: &SmtpConfig) -> Result<(), DomainError> {
        *self.config.lock().unwrap() = Some(config.clone());
        Ok(())
    }
}

#[derive(Default)]
struct MockSmtpTester {
    last_tested_recipient: Mutex<Option<String>>,
    fail_test: Mutex<bool>,
}

#[async_trait]
impl SmtpTester for MockSmtpTester {
    async fn test_connection(
        &self,
        _config: &SmtpConfig,
        test_recipient: &str,
        _locale: MessageLocale,
    ) -> Result<(), DomainError> {
        if *self.fail_test.lock().unwrap() {
            return Err(DomainError::DeliveryError(
                "Simulated connection timeout".to_string(),
            ));
        }
        *self.last_tested_recipient.lock().unwrap() = Some(test_recipient.to_string());
        Ok(())
    }
}

#[tokio::test]
async fn test_smtp_management_and_testing_lifecycle() {
    let repo = Arc::new(MockSmtpConfigRepo::default());
    let tester = Arc::new(MockSmtpTester::default());

    let get_uc = GetSmtpConfigUseCase::new(repo.clone());
    let save_uc = SaveSmtpConfigUseCase::new(repo.clone());
    let test_uc = TestSmtpConnectionUseCase::new(repo.clone(), tester.clone());

    let initial = get_uc.execute().await.unwrap();
    assert!(initial.is_none());

    let no_config_test = test_uc
        .execute(None, "dest@example.com", MessageLocale::English)
        .await;
    assert!(matches!(
        no_config_test,
        Err(DomainError::SmtpNotConfigured)
    ));

    let missing_secret = save_uc
        .execute(SaveSmtpConfigInput {
            host: "smtp.example.com".to_string(),
            port: 587,
            username: "u".to_string(),
            password: SmtpPasswordInput::KeepStored,
            encryption: SmtpEncryption::StartTls,
            sender_email: "u@example.com".to_string(),
            sender_name: None,
        })
        .await;
    assert!(matches!(missing_secret, Err(DomainError::InvalidInput(_))));

    let empty_host = save_uc
        .execute(SaveSmtpConfigInput {
            host: "".to_string(),
            port: 587,
            username: "u".to_string(),
            password: SmtpPasswordInput::Replace("p".to_string()),
            encryption: SmtpEncryption::StartTls,
            sender_email: "u@example.com".to_string(),
            sender_name: None,
        })
        .await;
    assert!(matches!(empty_host, Err(DomainError::InvalidInput(_))));

    let zero_port = save_uc
        .execute(SaveSmtpConfigInput {
            host: "smtp.example.com".to_string(),
            port: 0,
            username: "u".to_string(),
            password: SmtpPasswordInput::Replace("p".to_string()),
            encryption: SmtpEncryption::StartTls,
            sender_email: "u@example.com".to_string(),
            sender_name: None,
        })
        .await;
    assert!(matches!(zero_port, Err(DomainError::InvalidInput(_))));

    let invalid_email = save_uc
        .execute(SaveSmtpConfigInput {
            host: "smtp.example.com".to_string(),
            port: 587,
            username: "u".to_string(),
            password: SmtpPasswordInput::Replace("p".to_string()),
            encryption: SmtpEncryption::StartTls,
            sender_email: "notanemail".to_string(),
            sender_name: None,
        })
        .await;
    assert!(matches!(invalid_email, Err(DomainError::InvalidInput(_))));

    let saved = save_uc
        .execute(SaveSmtpConfigInput {
            host: "smtp.gmail.com".to_string(),
            port: 587,
            username: "moncompte@gmail.com".to_string(),
            password: SmtpPasswordInput::Replace("apppassword1234".to_string()),
            encryption: SmtpEncryption::StartTls,
            sender_email: "moncompte@gmail.com".to_string(),
            sender_name: Some("Foxing".to_string()),
        })
        .await
        .unwrap();

    assert_eq!(saved.host, "smtp.gmail.com");
    assert_eq!(saved.port, 587);
    assert_eq!(saved.username, "moncompte@gmail.com");
    assert_eq!(saved.encryption, SmtpEncryption::StartTls);
    assert_eq!(saved.sender_name, Some("Foxing".to_string()));

    let fetched = get_uc.execute().await.unwrap();
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().host, "smtp.gmail.com");

    let kept_secret = save_uc
        .execute(SaveSmtpConfigInput {
            host: "smtp.gmail.com".to_string(),
            port: 465,
            username: "moncompte@gmail.com".to_string(),
            password: SmtpPasswordInput::from_submitted(String::new()),
            encryption: SmtpEncryption::Tls,
            sender_email: "moncompte@gmail.com".to_string(),
            sender_name: None,
        })
        .await
        .unwrap();
    assert_eq!(kept_secret.password, "apppassword1234");
    assert_eq!(kept_secret.id, saved.id);
    assert_eq!(get_uc.execute().await.unwrap().unwrap().port, 465);

    let test_res = test_uc
        .execute(None, "dest@kindle.com", MessageLocale::English)
        .await;
    assert!(test_res.is_ok());
    assert_eq!(
        tester.last_tested_recipient.lock().unwrap().as_deref(),
        Some("dest@kindle.com")
    );

    let invalid_test_email = test_uc
        .execute(None, "bademail", MessageLocale::English)
        .await;
    assert!(matches!(
        invalid_test_email,
        Err(DomainError::InvalidInput(_))
    ));

    let override_cfg = SmtpConfig::new(
        "smtp.live.com",
        587,
        "live@live.com",
        "pass",
        SmtpEncryption::StartTls,
        "live@live.com",
        None,
    )
    .unwrap();
    let test_override = test_uc
        .execute(Some(override_cfg), "dest@kobo.com", MessageLocale::English)
        .await;
    assert!(test_override.is_ok());
    assert_eq!(
        tester.last_tested_recipient.lock().unwrap().as_deref(),
        Some("dest@kobo.com")
    );

    *tester.fail_test.lock().unwrap() = true;
    let failed_test = test_uc
        .execute(None, "dest@kindle.com", MessageLocale::English)
        .await;
    assert!(matches!(failed_test, Err(DomainError::DeliveryError(_))));
}

struct MockCalibreImporter {
    report_to_return: domain::CalibreImportReport,
    uploads: Mutex<Vec<(std::path::PathBuf, bool)>>,
}

impl MockCalibreImporter {
    fn returning(report_to_return: domain::CalibreImportReport) -> Self {
        Self {
            report_to_return,
            uploads: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait::async_trait]
impl domain::CalibreLibraryImporter for MockCalibreImporter {
    async fn import_from_path(
        &self,
        _library_path: &std::path::Path,
    ) -> Result<domain::CalibreImportReport, DomainError> {
        Ok(self.report_to_return.clone())
    }

    async fn import_from_upload(
        &self,
        uploaded_file: &std::path::Path,
        declared_archive: bool,
    ) -> Result<domain::CalibreImportReport, DomainError> {
        self.uploads
            .lock()
            .unwrap()
            .push((uploaded_file.to_path_buf(), declared_archive));
        Ok(self.report_to_return.clone())
    }
}

struct PassThroughPaths;

impl domain::ImportPathPolicy for PassThroughPaths {
    fn resolve(&self, requested: &std::path::Path) -> Result<std::path::PathBuf, DomainError> {
        Ok(requested.to_path_buf())
    }
}

struct DenyAllPaths;

impl domain::ImportPathPolicy for DenyAllPaths {
    fn resolve(&self, _requested: &std::path::Path) -> Result<std::path::PathBuf, DomainError> {
        Err(DomainError::SecurityError("outside import root".into()))
    }
}

#[tokio::test]
async fn test_import_from_path_is_refused_when_policy_rejects_the_path() {
    let importer = Arc::new(MockCalibreImporter::returning(
        domain::CalibreImportReport::default(),
    ));
    let use_case = ImportCalibreUseCase::new(
        importer,
        Arc::new(DenyAllPaths),
        Arc::new(MockStorage::default()),
    );
    let outcome = use_case
        .import_from_path(std::path::Path::new("/etc"))
        .await;
    assert!(matches!(outcome, Err(DomainError::SecurityError(_))));
}

#[tokio::test]
async fn test_import_calibre_use_case() {
    let mock_report = domain::CalibreImportReport {
        books_imported: 5,
        books_updated: 2,
        authors_imported: 3,
        files_imported: 4,
        books_skipped: 1,
        errors: vec!["Book skipped due to missing author".into()],
    };
    let importer = Arc::new(MockCalibreImporter::returning(mock_report.clone()));
    let storage = Arc::new(MockStorage::default());
    let use_case = ImportCalibreUseCase::new(
        importer.clone(),
        Arc::new(PassThroughPaths),
        storage.clone(),
    );

    let res_path = use_case
        .import_from_path(std::path::Path::new("/tmp/calibre"))
        .await
        .unwrap();
    assert_eq!(res_path, mock_report);

    let archive_stream = stream::iter(vec![Ok::<Bytes, std::io::Error>(Bytes::from_static(
        b"PK...",
    ))])
    .boxed();
    let res_archive = use_case
        .import_from_upload("Library.ZIP", archive_stream)
        .await
        .unwrap();
    assert_eq!(res_archive, mock_report);

    let db_stream = stream::iter(vec![Ok::<Bytes, std::io::Error>(Bytes::from_static(
        b"SQLite...",
    ))])
    .boxed();
    let res_db = use_case
        .import_from_upload("metadata.db", db_stream)
        .await
        .unwrap();
    assert_eq!(res_db, mock_report);

    let uploads = importer.uploads.lock().unwrap().clone();
    assert_eq!(
        uploads
            .iter()
            .map(|(_, archive)| *archive)
            .collect::<Vec<_>>(),
        vec![true, false]
    );
    assert!(uploads.iter().all(|(path, _)| path.starts_with("tmp")));
    assert!(
        storage.files.lock().unwrap().is_empty(),
        "uploaded temp files must be removed"
    );

    let empty = use_case
        .import_from_upload(
            "metadata.db",
            stream::iter(Vec::<Result<Bytes, std::io::Error>>::new()).boxed(),
        )
        .await;
    assert!(
        matches!(empty, Err(DomainError::ValidationError(_))),
        "{empty:?}"
    );
}

struct RecordingStorage {
    inner: MockStorage,
    events: Arc<Mutex<Vec<String>>>,
    fail_delete_path: Option<String>,
}

impl RecordingStorage {
    fn new(events: Arc<Mutex<Vec<String>>>, fail_delete_path: Option<&str>) -> Self {
        Self {
            inner: MockStorage::default(),
            events,
            fail_delete_path: fail_delete_path.map(str::to_string),
        }
    }
}

#[async_trait]
impl FileStorage for RecordingStorage {
    async fn save_file(
        &self,
        relative_path: &str,
        stream: ByteStream<'_>,
    ) -> Result<u64, DomainError> {
        self.inner.save_file(relative_path, stream).await
    }

    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError> {
        self.inner.save_bytes(relative_path, data).await
    }

    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError> {
        self.inner.get_file_stream(relative_path).await
    }

    async fn open_file(&self, relative_path: &str) -> Result<Box<dyn StoredFile>, DomainError> {
        self.inner.open_file(relative_path).await
    }

    async fn move_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
        self.inner.move_file(from, to).await
    }

    async fn replace_file(&self, from: &str, to: &str) -> Result<(), DomainError> {
        self.inner.replace_file(from, to).await
    }

    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("delete:{relative_path}"));
        if self.fail_delete_path.as_deref() == Some(relative_path) {
            return Err(DomainError::StorageError(
                "simulated disk error".to_string(),
            ));
        }
        self.inner.delete_file(relative_path).await
    }

    async fn fingerprint(&self, relative_path: &str) -> Result<FileFingerprint, DomainError> {
        self.inner.fingerprint(relative_path).await
    }

    async fn claim_unique_directory(&self, relative_base: &str) -> Result<String, DomainError> {
        self.inner.claim_unique_directory(relative_base).await
    }

    async fn remove_empty_directory(&self, relative_path: &str) -> Result<(), DomainError> {
        self.inner.remove_empty_directory(relative_path).await
    }

    async fn prune_directory_if_empty(&self, relative_path: &str) -> Result<(), DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("prune:{relative_path}"));
        self.inner.prune_directory_if_empty(relative_path).await
    }

    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError> {
        self.inner.sanitize_path_component(name)
    }

    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError> {
        self.inner.get_local_path(relative_path)
    }
}

struct RecordingCatalog {
    inner: Arc<MockCatalog>,
    events: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl LibraryUnitOfWork for RecordingCatalog {
    async fn register_book(
        &self,
        registration: BookRegistration,
    ) -> Result<RegisteredBook, DomainError> {
        self.inner.register_book(registration).await
    }

    async fn revise_book(
        &self,
        book: Book,
        contributors: ContributorList,
        classification: Classification,
    ) -> Result<Book, DomainError> {
        self.inner
            .revise_book(book, contributors, classification)
            .await
    }

    async fn delete_book(&self, book_id: Uuid) -> Result<domain::DeletedBook, DomainError> {
        let deleted = self.inner.delete_book(book_id).await?;
        self.events.lock().unwrap().push(format!("db:{book_id}"));
        Ok(deleted)
    }
}

#[tokio::test]
async fn delete_book_use_case_commits_db_before_removing_files_and_prunes_directories() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let authors = Arc::new(MockAuthorRepo::default());
    let books = Arc::new(MockBookRepo::default());
    let files = Arc::new(MockBookFileRepo::default());
    let catalog = Arc::new(MockCatalog::new(authors, books.clone(), files.clone()));
    let recording_catalog = Arc::new(RecordingCatalog {
        inner: catalog.clone(),
        events: events.clone(),
    });
    let storage = Arc::new(RecordingStorage::new(events.clone(), None));
    storage
        .save_bytes("library/Ada/Volume/Volume.epub", b"epub")
        .await
        .unwrap();
    storage
        .save_bytes("library/Ada/Volume/cover.png", b"png")
        .await
        .unwrap();

    let registered = catalog
        .register_book(BookRegistration {
            contributors: ContributorList::authors_from_byline("Ada").unwrap(),
            classification: Classification::default(),
            publication: Publication::default(),
            title_sort: None,
            added_at: None,
            title: "Volume".to_string(),
            description: None,
            cover_path: Some("library/Ada/Volume/cover.png".to_string()),
            files: vec![domain::NewBookFile {
                format: BookFormat::Epub,
                file_path: "library/Ada/Volume/Volume.epub".to_string(),
                size_bytes: 4,
                digest: ContentDigest::from_hex("a".repeat(64)).unwrap(),
            }],
        })
        .await
        .unwrap();

    let use_case = application::DeleteBookUseCase::new(recording_catalog, storage.clone());
    use_case.execute(registered.book.id).await.unwrap();

    let recorded = events.lock().unwrap().clone();
    assert_eq!(recorded[0], format!("db:{}", registered.book.id));
    assert!(recorded.contains(&"delete:library/Ada/Volume/Volume.epub".to_string()));
    assert!(recorded.contains(&"delete:library/Ada/Volume/cover.png".to_string()));
    assert_eq!(
        recorded
            .iter()
            .filter(|e| e.starts_with("prune:"))
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            "prune:library/Ada/Volume".to_string(),
            "prune:library/Ada".to_string()
        ]
    );
    assert!(storage.inner.files.lock().unwrap().is_empty());
}

#[tokio::test]
async fn delete_book_use_case_keeps_files_when_db_fails_and_continues_on_single_file_error() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let authors = Arc::new(MockAuthorRepo::default());
    let books = Arc::new(MockBookRepo::default());
    let files = Arc::new(MockBookFileRepo::default());
    let catalog = Arc::new(MockCatalog::new(authors, books.clone(), files.clone()));
    let storage = Arc::new(RecordingStorage::new(
        events.clone(),
        Some("library/Ada/Volume/Volume.epub"),
    ));
    storage
        .save_bytes("library/Ada/Volume/Volume.epub", b"epub")
        .await
        .unwrap();
    storage
        .save_bytes("library/Ada/Volume/cover.png", b"png")
        .await
        .unwrap();

    let registered = catalog
        .register_book(BookRegistration {
            contributors: ContributorList::authors_from_byline("Ada").unwrap(),
            classification: Classification::default(),
            publication: Publication::default(),
            title_sort: None,
            added_at: None,
            title: "Volume".to_string(),
            description: None,
            cover_path: Some("library/Ada/Volume/cover.png".to_string()),
            files: vec![domain::NewBookFile {
                format: BookFormat::Epub,
                file_path: "library/Ada/Volume/Volume.epub".to_string(),
                size_bytes: 4,
                digest: ContentDigest::from_hex("b".repeat(64)).unwrap(),
            }],
        })
        .await
        .unwrap();

    *catalog.fail_on_register.lock().unwrap() = true;
    let use_case = application::DeleteBookUseCase::new(catalog.clone(), storage.clone());
    let failed = use_case.execute(registered.book.id).await;
    assert!(matches!(failed, Err(DomainError::RepositoryError(_))));
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(storage.inner.files.lock().unwrap().len(), 2);

    *catalog.fail_on_register.lock().unwrap() = false;
    let deleted = use_case.execute(registered.book.id).await.unwrap();
    assert_eq!(deleted.book_id, registered.book.id);
    assert!(storage
        .inner
        .files
        .lock()
        .unwrap()
        .contains_key("library/Ada/Volume/Volume.epub"));
    assert!(!storage
        .inner
        .files
        .lock()
        .unwrap()
        .contains_key("library/Ada/Volume/cover.png"));
}
