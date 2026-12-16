use crate::errors::DomainError;
use crate::storage::toc_title;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_BOOKMARKS_PER_FILE: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChapterLocator {
    pub chapter: u32,
    pub progress: f64,
}

impl ChapterLocator {
    pub fn new(chapter: u32, progress: f64) -> Result<Self, DomainError> {
        Ok(Self {
            chapter,
            progress: fraction(progress, "Chapter progress")?,
        })
    }

    pub fn within(self, chapters: u32) -> Result<Self, DomainError> {
        if self.chapter < chapters {
            Ok(self)
        } else {
            Err(DomainError::ValidationError(format!(
                "Chapter {} is past the last chapter of this book",
                self.chapter
            )))
        }
    }

    pub fn book_percentage(self, chapters: u32) -> f64 {
        if chapters == 0 {
            return 0.0;
        }
        ((f64::from(self.chapter) + self.progress) / f64::from(chapters)).clamp(0.0, 1.0)
    }

    pub fn at_percentage(percentage: f64, chapters: u32) -> Option<Self> {
        if chapters == 0 || !percentage.is_finite() {
            return None;
        }
        let position = percentage.clamp(0.0, 1.0) * f64::from(chapters);
        let chapter = (position.floor() as u32).min(chapters - 1);
        Some(Self {
            chapter,
            progress: (position - f64::from(chapter)).clamp(0.0, 1.0),
        })
    }
}

pub fn fraction(value: f64, what: &str) -> Result<f64, DomainError> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(DomainError::ValidationError(format!(
            "{what} must be a number between 0 and 1"
        )))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingProgress {
    pub user_id: Uuid,
    pub file_id: Uuid,
    pub percentage: f64,
    pub locator: Option<ChapterLocator>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: Uuid,
    pub user_id: Uuid,
    pub file_id: Uuid,
    pub locator: ChapterLocator,
    pub label: String,
    pub created_at: DateTime<Utc>,
}

impl Bookmark {
    pub fn new(
        user_id: Uuid,
        file_id: Uuid,
        locator: ChapterLocator,
        label: &str,
    ) -> Result<Self, DomainError> {
        let label = toc_title(&label.replace(char::is_control, " "))
            .ok_or_else(|| DomainError::ValidationError("A bookmark needs a label".to_string()))?;
        Ok(Self {
            id: Uuid::new_v4(),
            user_id,
            file_id,
            locator,
            label,
            created_at: Utc::now(),
        })
    }
}

#[async_trait]
pub trait ReadingRepository: Send + Sync {
    async fn progress(
        &self,
        user_id: Uuid,
        file_id: Uuid,
    ) -> Result<Option<ReadingProgress>, DomainError>;
    async fn save_progress(&self, progress: &ReadingProgress) -> Result<(), DomainError>;
    async fn bookmarks(&self, user_id: Uuid, file_id: Uuid) -> Result<Vec<Bookmark>, DomainError>;
    async fn add_bookmark(&self, bookmark: &Bookmark, limit: usize) -> Result<bool, DomainError>;
    async fn delete_bookmark(&self, user_id: Uuid, id: Uuid) -> Result<bool, DomainError>;
}
