use crate::errors::DomainError;
use crate::invalid_input::{InputField, InputProblem, InvalidInput};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

pub const MAX_SERIES_NAME_CHARS: usize = 512;
pub const MAX_TAG_CHARS: usize = 256;
pub const MAX_TAGS_PER_BOOK: usize = 100;
pub const MAX_SERIES_INDEX: f64 = 1_000_000.0;

pub(crate) fn refused(field: InputField, problem: InputProblem) -> DomainError {
    DomainError::InvalidInput(InvalidInput::new(field, problem))
}

pub(crate) fn validated_label(
    raw: &str,
    field: InputField,
    max_chars: usize,
) -> Result<String, DomainError> {
    let label = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if label.is_empty() {
        return Err(refused(field, InputProblem::Empty));
    }
    if label.chars().any(char::is_control) {
        return Err(refused(field, InputProblem::ControlCharacters));
    }
    if label.chars().nth(max_chars).is_some() {
        return Err(refused(field, InputProblem::TooLong { max_chars }));
    }
    Ok(label)
}

pub fn validated_series_name(raw: &str) -> Result<String, DomainError> {
    validated_label(raw, InputField::Series, MAX_SERIES_NAME_CHARS)
}

pub fn validated_tag_name(raw: &str) -> Result<String, DomainError> {
    validated_label(raw, InputField::Tag, MAX_TAG_CHARS)
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct SeriesIndex(f64);

impl Eq for SeriesIndex {}

impl SeriesIndex {
    pub fn new(value: f64) -> Result<Self, DomainError> {
        if !value.is_finite() || !(0.0..=MAX_SERIES_INDEX).contains(&value) {
            return Err(refused(
                InputField::SeriesIndex,
                InputProblem::Malformed {
                    reason: "must be a number between 0 and 1000000",
                },
            ));
        }
        Ok(Self(value))
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let value = raw.trim().replace(',', ".").parse::<f64>().map_err(|_| {
            refused(
                InputField::SeriesIndex,
                InputProblem::Malformed {
                    reason: "must be a number such as 2 or 2.5",
                },
            )
        })?;
        Self::new(value)
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

impl fmt::Display for SeriesIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.fract() == 0.0 {
            write!(f, "{}", self.0 as u64)
        } else {
            write!(f, "{}", self.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Series {
    pub id: Uuid,
    pub name: String,
    pub sort_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesEntry {
    pub series: Series,
    pub index: SeriesIndex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesPlacement {
    pub name: String,
    pub sort_name: Option<String>,
    pub index: SeriesIndex,
}

impl SeriesPlacement {
    pub fn new(name: &str, index: SeriesIndex) -> Result<Self, DomainError> {
        Ok(Self {
            name: validated_series_name(name)?,
            sort_name: None,
            index,
        })
    }

    pub fn with_sort_name(mut self, sort_name: Option<&str>) -> Result<Self, DomainError> {
        self.sort_name = sort_name
            .filter(|sort| !sort.trim().is_empty())
            .map(validated_series_name)
            .transpose()?;
        Ok(self)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagList(Vec<String>);

impl TagList {
    pub fn new<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Result<Self, DomainError> {
        let mut tags: Vec<String> = Vec::new();
        for name in names {
            let name = validated_tag_name(name.as_ref())?;
            if !tags
                .iter()
                .any(|kept| kept.to_lowercase() == name.to_lowercase())
            {
                tags.push(name);
            }
        }
        if tags.len() > MAX_TAGS_PER_BOOK {
            return Err(refused(
                InputField::Tag,
                InputProblem::Malformed {
                    reason: "lists more tags than a book can hold",
                },
            ));
        }
        Ok(Self(tags))
    }

    pub fn from_comma_list(raw: &str) -> Result<Self, DomainError> {
        Self::new(raw.split(',').filter(|name| !name.trim().is_empty()))
    }

    pub fn items(&self) -> &[String] {
        &self.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Classification {
    pub series: Option<SeriesPlacement>,
    pub tags: TagList,
}

impl Classification {
    pub fn of(series: &Option<SeriesEntry>, tags: &[Tag]) -> Result<Self, DomainError> {
        Ok(Self {
            series: series
                .as_ref()
                .map(|entry| SeriesPlacement::new(&entry.series.name, entry.index))
                .transpose()?,
            tags: TagList::new(tags.iter().map(|tag| tag.name.as_str()))?,
        })
    }
}
