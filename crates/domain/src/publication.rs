use crate::classification::{refused, validated_label};
use crate::errors::DomainError;
use crate::invalid_input::{InputField, InputProblem};
use chrono::NaiveDate;
use isbn::{Isbn, Isbn13};
use isolang::Language;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

pub const MAX_PUBLISHER_CHARS: usize = 512;
pub const MAX_LANGUAGES_PER_BOOK: usize = 16;
pub const MAX_IDENTIFIERS_PER_BOOK: usize = 32;
pub const MAX_IDENTIFIER_SCHEME_CHARS: usize = 32;
pub const MAX_IDENTIFIER_VALUE_CHARS: usize = 256;
pub const ISBN_SCHEME: &str = "isbn";

pub fn validated_publisher(raw: &str) -> Result<String, DomainError> {
    validated_label(raw, InputField::Publisher, MAX_PUBLISHER_CHARS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LanguageCode(Language);

const BIBLIOGRAPHIC_CODES: [(&str, &str); 20] = [
    ("alb", "sqi"),
    ("arm", "hye"),
    ("baq", "eus"),
    ("bur", "mya"),
    ("chi", "zho"),
    ("cze", "ces"),
    ("dut", "nld"),
    ("fre", "fra"),
    ("geo", "kat"),
    ("ger", "deu"),
    ("gre", "ell"),
    ("ice", "isl"),
    ("mac", "mkd"),
    ("mao", "mri"),
    ("may", "msa"),
    ("per", "fas"),
    ("rum", "ron"),
    ("slo", "slk"),
    ("tib", "bod"),
    ("wel", "cym"),
];

fn bibliographic_to_terminology(code: &str) -> Option<&'static str> {
    BIBLIOGRAPHIC_CODES
        .iter()
        .find(|(bibliographic, _)| *bibliographic == code)
        .map(|(_, terminology)| *terminology)
}

fn language_named(raw: &str) -> Option<Language> {
    let wanted = raw.trim().to_lowercase();
    let wanted_autonym = wanted.clone();
    Language::match_names(move |name| name.to_lowercase() == wanted)
        .next()
        .or_else(|| {
            Language::match_autonyms(move |name| name.to_lowercase() == wanted_autonym).next()
        })
}

impl LanguageCode {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let primary = raw
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if primary.is_empty() {
            return Err(refused(InputField::Language, InputProblem::Empty));
        }
        let primary = bibliographic_to_terminology(&primary).unwrap_or(&primary);
        Language::from_str(primary)
            .ok()
            .or_else(|| language_named(raw))
            .map(Self)
            .ok_or_else(|| {
                refused(
                    InputField::Language,
                    InputProblem::Malformed {
                        reason: "is not an ISO 639 language code",
                    },
                )
            })
    }

    pub fn code(self) -> &'static str {
        self.0.to_639_3()
    }

    pub fn tag(self) -> &'static str {
        self.0.to_639_1().unwrap_or_else(|| self.0.to_639_3())
    }

    pub fn name(self) -> &'static str {
        self.0.to_autonym().unwrap_or_else(|| self.0.to_name())
    }
}

impl TryFrom<String> for LanguageCode {
    type Error = DomainError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<LanguageCode> for String {
    fn from(code: LanguageCode) -> Self {
        code.tag().to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PartialDate(String);

impl PartialDate {
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        let raw = raw.trim();
        let day = raw
            .get(..10)
            .filter(|_| raw.len() == 10 || matches!(raw.as_bytes().get(10), Some(b'T' | b' ')));
        let malformed = || {
            refused(
                InputField::PublicationDate,
                InputProblem::Malformed {
                    reason:
                        "is not a year, a year and month, or a date (YYYY, YYYY-MM, YYYY-MM-DD)",
                },
            )
        };
        if raw.is_empty() {
            return Err(refused(InputField::PublicationDate, InputProblem::Empty));
        }
        let normalized = match (raw.len(), day) {
            (4, _) => NaiveDate::parse_from_str(&format!("{raw}-01-01"), "%Y-%m-%d")
                .map(|_| raw.to_string()),
            (7, _) => {
                NaiveDate::parse_from_str(&format!("{raw}-01"), "%Y-%m-%d").map(|_| raw.to_string())
            }
            (_, Some(day)) => NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|_| day.to_string()),
            _ => return Err(malformed()),
        };
        normalized.map(Self).map_err(|_| malformed())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn year(&self) -> &str {
        &self.0[..4]
    }
}

impl TryFrom<String> for PartialDate {
    type Error = DomainError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<PartialDate> for String {
    fn from(date: PartialDate) -> Self {
        date.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identifier {
    pub scheme: String,
    pub value: String,
}

impl Identifier {
    pub fn new(scheme: &str, value: &str) -> Result<Self, DomainError> {
        let scheme = scheme.trim().to_ascii_lowercase();
        let scheme_is_plain = !scheme.is_empty()
            && scheme.len() <= MAX_IDENTIFIER_SCHEME_CHARS
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !scheme_is_plain {
            return Err(refused(
                InputField::Identifier,
                InputProblem::Malformed {
                    reason: "has a type that is not a short word of letters, digits, - or _",
                },
            ));
        }
        let value = if scheme == ISBN_SCHEME {
            Isbn::from_str(value.trim())
                .map(|isbn| match isbn {
                    Isbn::_10(isbn10) => Isbn13::from(isbn10).to_string(),
                    Isbn::_13(isbn13) => isbn13.to_string(),
                })
                .map_err(|_| {
                    refused(
                        InputField::Identifier,
                        InputProblem::Malformed {
                            reason: "is not a valid ISBN-10 or ISBN-13",
                        },
                    )
                })?
        } else {
            validated_label(value, InputField::Identifier, MAX_IDENTIFIER_VALUE_CHARS)?
        };
        Ok(Self { scheme, value })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publication {
    pub publisher: Option<String>,
    pub published: Option<PartialDate>,
    pub languages: Vec<LanguageCode>,
    pub identifiers: Vec<Identifier>,
}

impl Publication {
    pub fn new(
        publisher: Option<&str>,
        published: Option<PartialDate>,
        languages: Vec<LanguageCode>,
        identifiers: Vec<Identifier>,
    ) -> Result<Self, DomainError> {
        let mut kept_languages: Vec<LanguageCode> = Vec::new();
        for language in languages {
            if !kept_languages.contains(&language) {
                kept_languages.push(language);
            }
        }
        let mut kept_identifiers: Vec<Identifier> = Vec::new();
        for identifier in identifiers {
            if !kept_identifiers
                .iter()
                .any(|kept| kept.scheme == identifier.scheme)
            {
                kept_identifiers.push(identifier);
            }
        }
        if kept_languages.len() > MAX_LANGUAGES_PER_BOOK {
            return Err(refused(
                InputField::Language,
                InputProblem::Malformed {
                    reason: "lists more languages than a book can hold",
                },
            ));
        }
        if kept_identifiers.len() > MAX_IDENTIFIERS_PER_BOOK {
            return Err(refused(
                InputField::Identifier,
                InputProblem::Malformed {
                    reason: "lists more identifiers than a book can hold",
                },
            ));
        }
        Ok(Self {
            publisher: publisher
                .filter(|name| !name.trim().is_empty())
                .map(validated_publisher)
                .transpose()?,
            published,
            languages: kept_languages,
            identifiers: kept_identifiers,
        })
    }

    pub fn isbn(&self) -> Option<&str> {
        self.identifiers
            .iter()
            .find(|identifier| identifier.scheme == ISBN_SCHEME)
            .map(|identifier| identifier.value.as_str())
    }
}
