use crate::contributors::BYLINE_SEPARATOR;
use crate::errors::DomainError;
use crate::metadata::ExtractedCover;
use crate::publication::LanguageCode;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const MAX_LOOKUP_QUERY_CHARS: usize = 300;
pub const MAX_CANDIDATES_PER_SOURCE: usize = 5;
pub const MAX_COVER_REFERENCE_CHARS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetadataSource {
    OpenLibrary,
    GoogleBooks,
}

impl MetadataSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenLibrary => "Open Library",
            Self::GoogleBooks => "Google Books",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataQuery {
    title: String,
    author: Option<String>,
    preferred_language: Option<LanguageCode>,
}

fn query_term(raw: &str, what: &str) -> Result<Option<String>, DomainError> {
    let term = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if term.chars().any(char::is_control) {
        return Err(DomainError::ValidationError(format!(
            "The {what} to look up contains control characters"
        )));
    }
    if term.chars().nth(MAX_LOOKUP_QUERY_CHARS).is_some() {
        return Err(DomainError::ValidationError(format!(
            "The {what} to look up is longer than {MAX_LOOKUP_QUERY_CHARS} characters"
        )));
    }
    Ok((!term.is_empty()).then_some(term))
}

impl MetadataQuery {
    pub fn new(title: &str, author: Option<&str>) -> Result<Self, DomainError> {
        let title = query_term(title, "title")?.ok_or_else(|| {
            DomainError::ValidationError("A title is needed to look a book up".to_string())
        })?;
        let first_author = author.and_then(|byline| byline.split(BYLINE_SEPARATOR.trim()).next());
        let author = first_author
            .map(|author| query_term(author, "author"))
            .transpose()?;
        Ok(Self {
            title,
            author: author.flatten(),
            preferred_language: None,
        })
    }

    pub fn preferring(mut self, language: LanguageCode) -> Self {
        self.preferred_language = Some(language);
        self
    }

    pub fn preferred_language(&self) -> Option<LanguageCode> {
        self.preferred_language
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn author(&self) -> Option<&str> {
        self.author.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CoverReference(String);

impl CoverReference {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let valid = !raw.is_empty()
            && raw.len() <= MAX_COVER_REFERENCE_CHARS
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        if valid {
            Ok(Self(raw.to_string()))
        } else {
            Err(DomainError::ValidationError(format!(
                "'{raw}' is not a cover reference"
            )))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for CoverReference {
    type Error = DomainError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<CoverReference> for String {
    fn from(reference: CoverReference) -> Self {
        reference.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetadataCandidate {
    pub source: MetadataSource,
    pub title: String,
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub languages: Vec<String>,
    pub isbn: Option<String>,
    pub cover: Option<CoverReference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpstreamProblem {
    Unreachable,
    TimedOut,
    ErrorStatus,
    TooLarge,
    InvalidResponse,
    NotConfigured,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamFailure {
    pub source: MetadataSource,
    pub problem: UpstreamProblem,
    pub status: Option<u16>,
    pub detail: String,
}

impl fmt::Display for UpstreamFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.source.name(), self.detail)
    }
}

#[async_trait]
pub trait MetadataProvider: Send + Sync {
    fn source(&self) -> MetadataSource;
    async fn search(&self, query: &MetadataQuery) -> Result<Vec<MetadataCandidate>, DomainError>;
    async fn cover(&self, reference: &CoverReference) -> Result<ExtractedCover, DomainError>;
}
