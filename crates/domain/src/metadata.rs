use crate::classification::{
    validated_tag_name, Classification, SeriesIndex, SeriesPlacement, TagList, MAX_TAGS_PER_BOOK,
};
use crate::contributors::ContributorRole;
use crate::entities::BookFormat;
use crate::errors::DomainError;
use crate::invalid_input::{InputField, InvalidInput};
use crate::publication::{
    validated_publisher, Identifier, LanguageCode, PartialDate, Publication,
    MAX_IDENTIFIERS_PER_BOOK, MAX_LANGUAGES_PER_BOOK,
};
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub title: Option<String>,
    pub contributors: Vec<ExtractedContributor>,
    pub series: Option<ExtractedSeries>,
    pub tags: Vec<String>,
    pub title_sort: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub languages: Vec<String>,
    pub identifiers: Vec<(String, String)>,
    pub description: Option<String>,
    pub cover_image: Option<ExtractedCover>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedContributor {
    pub name: String,
    pub sort_name: Option<String>,
    pub role: ContributorRole,
}

impl ExtractedContributor {
    pub fn author(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sort_name: None,
            role: ContributorRole::Author,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedSeries {
    pub name: String,
    pub sort_name: Option<String>,
    pub index: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ExtractedCover {
    pub data: Vec<u8>,
    pub mime_type: String,
    pub extension: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsableDetails {
    pub classification: Classification,
    pub publication: Publication,
    pub left_out: Vec<InvalidInput>,
}

impl UsableDetails {
    pub fn of(metadata: &ExtractedMetadata) -> Result<Self, DomainError> {
        let mut left_out = LeftOut::default();
        let series = match &metadata.series {
            Some(series) => usable_series(series, &mut left_out)?,
            None => None,
        };
        let tags = left_out.keep_each(&metadata.tags, |tag| validated_tag_name(tag))?;
        let publisher = metadata
            .publisher
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(validated_publisher);
        let publisher = left_out.keep(publisher)?;
        let published = left_out.keep(metadata.published.as_deref().map(PartialDate::parse))?;
        let languages =
            left_out.keep_each(&metadata.languages, |code| LanguageCode::parse(code))?;
        let identifiers = left_out.keep_each(&metadata.identifiers, |(scheme, value)| {
            Identifier::new(scheme, value)
        })?;
        Ok(Self {
            classification: Classification {
                series,
                tags: TagList::new(tags.iter().take(MAX_TAGS_PER_BOOK))?,
            },
            publication: Publication::new(
                publisher.as_deref(),
                published,
                languages.into_iter().take(MAX_LANGUAGES_PER_BOOK).collect(),
                identifiers
                    .into_iter()
                    .take(MAX_IDENTIFIERS_PER_BOOK)
                    .collect(),
            )?,
            left_out: left_out.0,
        })
    }

    pub fn fields_left_out(&self) -> Vec<InputField> {
        let mut fields = Vec::new();
        for invalid in &self.left_out {
            if !fields.contains(&invalid.field) {
                fields.push(invalid.field);
            }
        }
        fields
    }
}

fn usable_series(
    series: &ExtractedSeries,
    left_out: &mut LeftOut,
) -> Result<Option<SeriesPlacement>, DomainError> {
    let index = left_out.keep(series.index.map(SeriesIndex::new))?;
    let index = match index {
        Some(index) => index,
        None => SeriesIndex::new(1.0)?,
    };
    let Some(placement) = left_out.keep(Some(SeriesPlacement::new(&series.name, index)))? else {
        return Ok(None);
    };
    let sorted = placement
        .clone()
        .with_sort_name(series.sort_name.as_deref());
    Ok(Some(left_out.keep(Some(sorted))?.unwrap_or(placement)))
}

#[derive(Default)]
struct LeftOut(Vec<InvalidInput>);

impl LeftOut {
    fn keep<T>(
        &mut self,
        outcome: Option<Result<T, DomainError>>,
    ) -> Result<Option<T>, DomainError> {
        match outcome {
            Some(Err(DomainError::InvalidInput(invalid))) => {
                self.0.push(invalid);
                Ok(None)
            }
            other => other.transpose(),
        }
    }

    fn keep_each<R, T>(
        &mut self,
        raw: &[R],
        parse: impl Fn(&R) -> Result<T, DomainError>,
    ) -> Result<Vec<T>, DomainError> {
        let mut kept = Vec::with_capacity(raw.len());
        for value in raw {
            kept.extend(self.keep(Some(parse(value)))?);
        }
        Ok(kept)
    }
}

pub fn title_from_file_name(file_name: &str) -> Option<String> {
    std::path::Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.trim().to_string())
        .filter(|stem| !stem.is_empty())
}

pub fn author_and_title_from_file_name(file_name: &str) -> Option<(String, String)> {
    let stem = title_from_file_name(file_name)?;
    let (author, title) = stem.split_once(" - ")?;
    let (author, title) = (author.trim(), title.trim());
    (!author.is_empty() && !title.is_empty()).then(|| (author.to_string(), title.to_string()))
}

#[async_trait]
pub trait FormatExtractor: Send + Sync {
    fn supported_format(&self) -> BookFormat;
    async fn extract_from_path(
        &self,
        file_path: &std::path::Path,
    ) -> Result<ExtractedMetadata, DomainError>;
}

#[async_trait]
pub trait MetadataExtractorService: Send + Sync {
    async fn extract(
        &self,
        format: BookFormat,
        file_path: &std::path::Path,
    ) -> Result<ExtractedMetadata, DomainError>;
}
