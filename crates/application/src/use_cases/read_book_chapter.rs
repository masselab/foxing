use domain::{
    BookContentReader, BookFileRepository, BookFormat, ChapterLocation, DomainError, EpubChapter, FileStorage,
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

    pub async fn execute(&self, file_id: Uuid, page_index: usize) -> Result<EpubChapter, DomainError> {
        let located = self.locate(file_id, page_index).await?;
        self.read(located).await
    }

    pub async fn read(&self, located: LocatedChapter) -> Result<EpubChapter, DomainError> {
        self.content_reader
            .read_located_chapter(&located.local_path, located.location)
            .await
    }

    pub async fn count_chapters(&self, file_id: Uuid) -> Result<usize, DomainError> {
        let local_path = self.local_epub_path(file_id).await?;
        self.content_reader.count_chapters(&local_path).await
    }

    pub async fn locate(&self, file_id: Uuid, page_index: usize) -> Result<LocatedChapter, DomainError> {
        let local_path = self.local_epub_path(file_id).await?;
        let location = self.content_reader.locate_chapter(&local_path, page_index).await?;
        Ok(LocatedChapter { local_path, location })
    }

    async fn local_epub_path(&self, file_id: Uuid) -> Result<PathBuf, DomainError> {
        let book_file = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book file with ID '{file_id}' not found")))?;

        if book_file.format != BookFormat::Epub {
            return Err(DomainError::ValidationError(
                "Chapter extraction is only supported for EPUB format".to_string(),
            ));
        }

        self.file_storage.get_local_path(&book_file.file_path)
    }
}
