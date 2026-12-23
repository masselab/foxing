use crate::entities::validated_author_name;
use crate::errors::DomainError;
use crate::invalid_input::{InputField, InputProblem, InvalidInput};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_CONTRIBUTORS_PER_BOOK: usize = 64;
pub const UNCREDITED_DIRECTORY: &str = "uncredited";
pub const BYLINE_SEPARATOR: &str = " & ";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContributorRole {
    Author,
    Editor,
    Translator,
    Illustrator,
    Contributor,
}

impl ContributorRole {
    pub const ALL: [Self; 5] = [
        Self::Author,
        Self::Editor,
        Self::Translator,
        Self::Illustrator,
        Self::Contributor,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Author => "aut",
            Self::Editor => "edt",
            Self::Translator => "trl",
            Self::Illustrator => "ill",
            Self::Contributor => "ctb",
        }
    }

    pub fn from_code(code: &str) -> Result<Self, DomainError> {
        Self::ALL
            .into_iter()
            .find(|role| role.code() == code)
            .ok_or_else(|| {
                DomainError::RepositoryError(format!("Unknown contributor role '{code}'"))
            })
    }

    pub fn from_marc_relator(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "aut" | "cre" => Self::Author,
            "edt" | "edc" => Self::Editor,
            "trl" => Self::Translator,
            "ill" => Self::Illustrator,
            _ => Self::Contributor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub id: Uuid,
    pub name: String,
    pub sort_name: String,
}

impl Author {
    pub fn new(name: impl Into<String>) -> Result<Self, DomainError> {
        Self::with_sort_name(name, None)
    }

    pub fn with_sort_name(
        name: impl Into<String>,
        sort_name: Option<&str>,
    ) -> Result<Self, DomainError> {
        let name = validated_author_name(&name.into())?;
        let sort_name = match sort_name.map(str::trim).filter(|sort| !sort.is_empty()) {
            Some(sort) => validated_author_name(sort)?,
            None => author_sort_name(&name),
        };
        Ok(Self {
            id: Uuid::new_v4(),
            name,
            sort_name,
        })
    }
}

pub fn author_sort_name(name: &str) -> String {
    let name = name.trim();
    if name.contains(',') {
        return name.to_string();
    }
    let Some(parsed) = human_name::Name::parse(name) else {
        return name.to_string();
    };
    let surname = parsed.surname();
    let Some(start) = name.rfind(surname) else {
        return name.to_string();
    };
    let given = name[..start].trim();
    if given.is_empty() {
        return name.to_string();
    }
    let suffix = name[start + surname.len()..]
        .trim()
        .trim_start_matches(',')
        .trim();
    match suffix {
        "" => format!("{surname}, {given}"),
        suffix => format!("{surname}, {given} {suffix}"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contributor {
    pub author: Author,
    pub role: ContributorRole,
}

impl Contributor {
    pub fn author(author: Author) -> Self {
        Self {
            author,
            role: ContributorRole::Author,
        }
    }
}

pub fn credited(contributors: &[Contributor]) -> impl Iterator<Item = &Contributor> {
    let has_author = contributors
        .iter()
        .any(|contributor| contributor.role == ContributorRole::Author);
    contributors
        .iter()
        .filter(move |contributor| !has_author || contributor.role == ContributorRole::Author)
}

pub fn byline(contributors: &[Contributor]) -> String {
    credited(contributors)
        .map(|contributor| contributor.author.name.as_str())
        .collect::<Vec<_>>()
        .join(BYLINE_SEPARATOR)
}

pub fn secondary_contributors(contributors: &[Contributor]) -> Vec<&Contributor> {
    let credited_names: Vec<&Contributor> = credited(contributors).collect();
    contributors
        .iter()
        .filter(|contributor| !credited_names.contains(contributor))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributorName {
    pub name: String,
    pub sort_name: Option<String>,
    pub role: ContributorRole,
}

impl ContributorName {
    pub fn new(
        name: &str,
        sort_name: Option<&str>,
        role: ContributorRole,
    ) -> Result<Self, DomainError> {
        let name = validated_author_name(name)?;
        let sort_name = sort_name
            .map(str::trim)
            .filter(|sort| !sort.is_empty())
            .map(validated_author_name)
            .transpose()?;
        Ok(Self {
            name,
            sort_name,
            role,
        })
    }

    pub fn author(name: &str) -> Result<Self, DomainError> {
        Self::new(name, None, ContributorRole::Author)
    }

    fn same_credit(&self, other: &Self) -> bool {
        self.role == other.role && self.name.to_lowercase() == other.name.to_lowercase()
    }
}

pub fn split_byline(byline: &str) -> Vec<&str> {
    byline
        .split('&')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributorList(Vec<ContributorName>);

impl ContributorList {
    pub fn new(contributors: Vec<ContributorName>) -> Result<Self, DomainError> {
        let mut unique: Vec<ContributorName> = Vec::with_capacity(contributors.len());
        for contributor in contributors {
            if !unique.iter().any(|kept| kept.same_credit(&contributor)) {
                unique.push(contributor);
            }
        }
        if unique.len() > MAX_CONTRIBUTORS_PER_BOOK {
            return Err(DomainError::InvalidInput(InvalidInput::new(
                InputField::Author,
                InputProblem::Malformed {
                    reason: "names more contributors than a book can hold",
                },
            )));
        }
        Ok(Self(unique))
    }

    pub fn authors_from_byline(byline: &str) -> Result<Self, DomainError> {
        let authors = split_byline(byline)
            .into_iter()
            .map(ContributorName::author)
            .collect::<Result<Vec<_>, _>>()?;
        if authors.is_empty() {
            return Err(DomainError::InvalidInput(InvalidInput::new(
                InputField::Author,
                InputProblem::Empty,
            )));
        }
        Self::new(authors)
    }

    pub fn replacing_credited(
        self,
        current: &[Contributor],
    ) -> Result<ContributorList, DomainError> {
        let kept = secondary_contributors(current)
            .into_iter()
            .map(|contributor| ContributorName {
                name: contributor.author.name.clone(),
                sort_name: Some(contributor.author.sort_name.clone()),
                role: contributor.role,
            });
        Self::new(self.0.into_iter().chain(kept).collect())
    }

    pub fn items(&self) -> &[ContributorName] {
        &self.0
    }

    pub fn into_items(self) -> Vec<ContributorName> {
        self.0
    }

    pub fn directory_name(&self) -> &str {
        self.0
            .iter()
            .find(|contributor| contributor.role == ContributorRole::Author)
            .or(self.0.first())
            .map_or(UNCREDITED_DIRECTORY, |contributor| {
                contributor.name.as_str()
            })
    }
}
