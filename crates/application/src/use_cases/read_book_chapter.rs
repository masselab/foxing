use domain::{
    BookContentReader, BookFile, BookFileRepository, BookFormat, ChapterLocation, DomainError,
    EpubChapter, FileStorage, StoredEpub, TocEntry,
};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

pub struct LocatedChapter {
    local_path: PathBuf,
    pub location: ChapterLocation,
}

impl LocatedChapter {
    pub fn declared_bytes(&self) -> u64 {
        self.location.declared_bytes
    }
}

pub struct ReadableBook {
    pub file: BookFile,
    pub epub_chapters: Option<usize>,
    pub contents: Vec<TocEntry>,
}

pub struct ReadBookChapterUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    content_reader: Arc<dyn BookContentReader>,
}

impl ReadBookChapterUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        content_reader: Arc<dyn BookContentReader>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
            content_reader,
        }
    }

    pub async fn execute(
        &self,
        file_id: Uuid,
        page_index: usize,
    ) -> Result<EpubChapter, DomainError> {
        let located = self.locate(file_id, page_index).await?;
        self.read(located).await
    }

    pub async fn read(&self, located: LocatedChapter) -> Result<EpubChapter, DomainError> {
        self.content_reader
            .read_located_chapter(&located.local_path, located.location)
            .await
    }

    pub async fn count_chapters(&self, file_id: Uuid) -> Result<usize, DomainError> {
        let epub = self.stored_epub(file_id).await?;
        self.content_reader.count_chapters(&epub).await
    }

    pub async fn open_for_reading(&self, file_id: Uuid) -> Result<ReadableBook, DomainError> {
        let file = self.book_file(file_id).await?;
        let (epub_chapters, contents) = match file.format {
            BookFormat::Epub => {
                let epub = self.stored_epub_of(&file).await?;
                let chapters = self.content_reader.count_chapters(&epub).await?;
                let contents = self.content_reader.table_of_contents(&epub).await?;
                (Some(chapters), contents)
            }
            BookFormat::Pdf => {
                self.file_storage.open_file(&file.file_path).await?;
                (None, Vec::new())
            }
        };
        Ok(ReadableBook {
            file,
            epub_chapters,
            contents,
        })
    }

    pub async fn locate(
        &self,
        file_id: Uuid,
        page_index: usize,
    ) -> Result<LocatedChapter, DomainError> {
        let epub = self.stored_epub(file_id).await?;
        let location = self
            .content_reader
            .locate_chapter(&epub, page_index)
            .await?;
        Ok(LocatedChapter {
            local_path: epub.local_path,
            location,
        })
    }

    async fn book_file(&self, file_id: Uuid) -> Result<BookFile, DomainError> {
        self.book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })
    }

    async fn stored_epub(&self, file_id: Uuid) -> Result<StoredEpub, DomainError> {
        let book_file = self.book_file(file_id).await?;
        self.stored_epub_of(&book_file).await
    }

    async fn stored_epub_of(&self, book_file: &BookFile) -> Result<StoredEpub, DomainError> {
        if book_file.format != BookFormat::Epub {
            return Err(DomainError::ValidationError(
                "Chapter extraction is only supported for EPUB format".to_string(),
            ));
        }

        Ok(StoredEpub {
            file_id: book_file.id,
            content_digest: self.book_file_repo.content_digest(book_file.id).await?,
            local_path: self.file_storage.get_local_path(&book_file.file_path)?,
        })
    }
}
