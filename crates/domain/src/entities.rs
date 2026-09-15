use crate::errors::DomainError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub id: Uuid,
    pub name: String,
}

impl Author {
    pub fn new(name: impl Into<String>) -> Result<Self, DomainError> {
        let name = name.into();
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::ValidationError(
                "Author name cannot be empty or whitespace".to_string(),
            ));
        }

        Ok(Self {
            id: Uuid::new_v4(),
            name: trimmed.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub id: Uuid,
    pub title: String,
    pub author_id: Uuid,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Book {
    pub fn new(
        title: impl Into<String>,
        author_id: Uuid,
        description: Option<String>,
        cover_path: Option<String>,
    ) -> Result<Self, DomainError> {
        let title = title.into();
        let trimmed_title = title.trim();
        if trimmed_title.is_empty() {
            return Err(DomainError::ValidationError(
                "Book title cannot be empty or whitespace".to_string(),
            ));
        }

        Ok(Self {
            id: Uuid::new_v4(),
            title: trimmed_title.to_string(),
            author_id,
            description: description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty()),
            cover_path: cover_path.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()),
            created_at: Utc::now(),
        })
    }

    pub fn update_metadata(
        &mut self,
        title: impl Into<String>,
        author_id: Uuid,
        description: Option<String>,
    ) -> Result<(), DomainError> {
        let title = title.into();
        let trimmed_title = title.trim();
        if trimmed_title.is_empty() {
            return Err(DomainError::ValidationError(
                "Book title cannot be empty or whitespace".to_string(),
            ));
        }

        self.title = trimmed_title.to_string();
        self.author_id = author_id;
        self.description = description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BookFormat {
    Epub,
    Pdf,
}

impl BookFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            BookFormat::Epub => "epub",
            BookFormat::Pdf => "pdf",
        }
    }

    pub fn from_extension(ext: &str) -> Result<Self, DomainError> {
        match ext.trim().to_lowercase().as_str() {
            "epub" => Ok(BookFormat::Epub),
            "pdf" => Ok(BookFormat::Pdf),
            other => Err(DomainError::UnsupportedFormat(other.to_string())),
        }
    }
}

impl std::fmt::Display for BookFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BookFormat::Epub => write!(f, "EPUB"),
            BookFormat::Pdf => write!(f, "PDF"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookFile {
    pub id: Uuid,
    pub book_id: Uuid,
    pub format: BookFormat,
    pub file_path: String,
    pub size_bytes: u64,
}

impl BookFile {
    pub fn new(
        book_id: Uuid,
        format: BookFormat,
        file_path: impl Into<String>,
        size_bytes: u64,
    ) -> Result<Self, DomainError> {
        let file_path = file_path.into();
        let trimmed_path = file_path.trim();
        if trimmed_path.is_empty() {
            return Err(DomainError::ValidationError(
                "Book file path cannot be empty".to_string(),
            ));
        }
        if size_bytes == 0 {
            return Err(DomainError::ValidationError(
                "Book file size must be greater than zero bytes".to_string(),
            ));
        }

        Ok(Self {
            id: Uuid::new_v4(),
            book_id,
            format,
            file_path: trimmed_path.to_string(),
            size_bytes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookSummary {
    pub id: Uuid,
    pub title: String,
    pub author_name: String,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub formats: Vec<BookFormat>,
    pub file_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BookSortOrder {
    #[default]
    Recent,
    TitleAsc,
    TitleDesc,
    AuthorAsc,
}

impl BookSortOrder {
    pub fn from_str_opt(s: &str) -> Result<Self, DomainError> {
        match s.trim().to_lowercase().as_str() {
            "recent" | "date" | "latest" => Ok(Self::Recent),
            "title" | "title_asc" => Ok(Self::TitleAsc),
            "title_desc" => Ok(Self::TitleDesc),
            "author" | "author_asc" => Ok(Self::AuthorAsc),
            other => Err(DomainError::ValidationError(format!(
                "Invalid sort order: {other}"
            ))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::TitleAsc => "title_asc",
            Self::TitleDesc => "title_desc",
            Self::AuthorAsc => "author_asc",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpubChapter {
    pub page_index: usize,
    pub total_pages: usize,
    pub title: Option<String>,
    pub html_content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompressionSummary {
    pub file_id: Uuid,
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
    pub bytes_saved: u64,
}

