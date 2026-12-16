use crate::use_cases::ReadBookChapterUseCase;
use chrono::Utc;
use domain::{
    fraction, Bookmark, ChapterLocator, DomainError, ReadingProgress, ReadingRepository,
    ReadingStatusRepository, User, MAX_BOOKMARKS_PER_FILE,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct TrackReadingUseCase {
    reading: Arc<dyn ReadingRepository>,
    statuses: Arc<dyn ReadingStatusRepository>,
    chapters: Arc<ReadBookChapterUseCase>,
}

impl TrackReadingUseCase {
    pub fn new(
        reading: Arc<dyn ReadingRepository>,
        statuses: Arc<dyn ReadingStatusRepository>,
        chapters: Arc<ReadBookChapterUseCase>,
    ) -> Self {
        Self {
            reading,
            statuses,
            chapters,
        }
    }

    async fn chapter_count(&self, file_id: Uuid) -> Result<u32, DomainError> {
        let chapters = self.chapters.count_chapters(file_id).await?;
        u32::try_from(chapters)
            .map_err(|_| DomainError::ValidationError("This book has too many chapters".into()))
    }

    async fn locator_in_book(
        &self,
        file_id: Uuid,
        locator: ChapterLocator,
    ) -> Result<(ChapterLocator, u32), DomainError> {
        let chapters = self.chapter_count(file_id).await?;
        Ok((locator.within(chapters)?, chapters))
    }

    pub async fn progress(
        &self,
        reader: &User,
        file_id: Uuid,
    ) -> Result<Option<ReadingProgress>, DomainError> {
        self.chapter_count(file_id).await?;
        self.reading.progress(reader.id, file_id).await
    }

    pub async fn resume_point(
        &self,
        reader: &User,
        file_id: Uuid,
        chapters: usize,
    ) -> Result<Option<ChapterLocator>, DomainError> {
        let chapters = u32::try_from(chapters).unwrap_or(u32::MAX);
        let saved = self.reading.progress(reader.id, file_id).await?;
        Ok(saved.and_then(|progress| match progress.locator {
            Some(locator) => locator.within(chapters).ok(),
            None => ChapterLocator::at_percentage(progress.percentage, chapters),
        }))
    }

    pub async fn save_progress(
        &self,
        reader: &User,
        file_id: Uuid,
        locator: Option<ChapterLocator>,
        percentage: Option<f64>,
    ) -> Result<ReadingProgress, DomainError> {
        let (locator, percentage) = match (locator, percentage) {
            (Some(locator), _) => {
                let (locator, chapters) = self.locator_in_book(file_id, locator).await?;
                (Some(locator), locator.book_percentage(chapters))
            }
            (None, Some(percentage)) => {
                self.chapter_count(file_id).await?;
                (None, fraction(percentage, "Percentage")?)
            }
            (None, None) => {
                return Err(DomainError::ValidationError(
                    "A reading position needs a chapter or a percentage".to_string(),
                ))
            }
        };
        let progress = ReadingProgress {
            user_id: reader.id,
            file_id,
            percentage,
            locator,
            updated_at: Utc::now(),
        };
        self.reading.save_progress(&progress).await?;
        self.statuses
            .start_reading_file(reader.id, file_id, progress.updated_at)
            .await?;
        Ok(progress)
    }

    pub async fn bookmarks(
        &self,
        reader: &User,
        file_id: Uuid,
    ) -> Result<Vec<Bookmark>, DomainError> {
        self.chapter_count(file_id).await?;
        self.reading.bookmarks(reader.id, file_id).await
    }

    pub async fn add_bookmark(
        &self,
        reader: &User,
        file_id: Uuid,
        locator: ChapterLocator,
        label: &str,
    ) -> Result<Bookmark, DomainError> {
        let (locator, _) = self.locator_in_book(file_id, locator).await?;
        let bookmark = Bookmark::new(reader.id, file_id, locator, label)?;
        if self
            .reading
            .add_bookmark(&bookmark, MAX_BOOKMARKS_PER_FILE)
            .await?
        {
            Ok(bookmark)
        } else {
            Err(DomainError::Conflict(format!(
                "A book keeps at most {MAX_BOOKMARKS_PER_FILE} bookmarks"
            )))
        }
    }

    pub async fn delete_bookmark(&self, reader: &User, id: Uuid) -> Result<(), DomainError> {
        if self.reading.delete_bookmark(reader.id, id).await? {
            Ok(())
        } else {
            Err(DomainError::NotFound(format!("Bookmark '{id}' not found")))
        }
    }
}
