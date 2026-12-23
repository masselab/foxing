use crate::error::input_problem;
use crate::i18n::Language;
use domain::DomainError;
use islands::{Icon, IconName, InputField};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadProblem {
    Duplicate,
    Unreadable,
    Unsupported,
    Invalid,
    UnusableMetadata,
    Failed,
}

impl UploadProblem {
    pub const ALL: [Self; 6] = [
        Self::Duplicate,
        Self::Unreadable,
        Self::Unsupported,
        Self::Invalid,
        Self::UnusableMetadata,
        Self::Failed,
    ];

    pub fn of_file(error: &DomainError) -> Self {
        Self::from_error(error).unwrap_or(Self::Failed)
    }

    pub fn from_error(error: &DomainError) -> Option<Self> {
        match error {
            DomainError::Conflict(_) => Some(Self::Duplicate),
            DomainError::ExtractionError(_) | DomainError::PluginError(_) => Some(Self::Unreadable),
            DomainError::UnsupportedFormat(_) => Some(Self::Unsupported),
            DomainError::ValidationError(_) | DomainError::InvalidInput(_) => Some(Self::Invalid),
            DomainError::UnusableMetadata(_) => Some(Self::UnusableMetadata),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Duplicate => "duplicate",
            Self::Unreadable => "unreadable",
            Self::Unsupported => "unsupported",
            Self::Invalid => "invalid",
            Self::UnusableMetadata => "unusable_metadata",
            Self::Failed => "failed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|problem| problem.code() == code)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadReport {
    pub added: Option<usize>,
    pub refused: Vec<UploadProblem>,
    pub to_check: Vec<InputField>,
}

fn field_code(field: InputField) -> Option<String> {
    serde_json::to_value(field)
        .ok()
        .and_then(|code| code.as_str().map(str::to_string))
}

fn field_from_code(code: &str) -> Option<InputField> {
    InputField::deserialize(Value::from(code)).ok()
}

pub fn distinct_fields(fields: impl Iterator<Item = InputField>) -> Vec<InputField> {
    let mut distinct = Vec::new();
    for field in fields {
        if !distinct.contains(&field) {
            distinct.push(field);
        }
    }
    distinct
}

impl UploadReport {
    pub fn from_query(
        added: Option<usize>,
        refused: Option<&str>,
        to_check: Option<&str>,
    ) -> Option<Self> {
        let refused: Vec<UploadProblem> = refused
            .unwrap_or_default()
            .split(',')
            .filter_map(UploadProblem::from_code)
            .collect();
        let to_check = distinct_fields(
            to_check
                .unwrap_or_default()
                .split(',')
                .filter_map(field_from_code),
        );
        (added.is_some() || !refused.is_empty()).then_some(Self {
            added,
            refused,
            to_check,
        })
    }

    pub fn query(&self) -> String {
        let added = self.added.map(|count| format!("uploaded={count}"));
        let refused = (!self.refused.is_empty()).then(|| {
            let codes: Vec<&str> = self.refused.iter().map(|problem| problem.code()).collect();
            format!("upload_error={}", codes.join(","))
        });
        let to_check = (!self.to_check.is_empty()).then(|| {
            let codes: Vec<String> = self
                .to_check
                .iter()
                .copied()
                .filter_map(field_code)
                .collect();
            format!("to_check={}", codes.join(","))
        });
        added
            .into_iter()
            .chain(refused)
            .chain(to_check)
            .collect::<Vec<_>>()
            .join("&")
    }

    pub fn single_failure(&self) -> Option<UploadProblem> {
        match (self.added, self.refused.as_slice()) {
            (None, [problem]) => Some(*problem),
            _ => None,
        }
    }

    pub fn refused_counts(&self) -> Vec<(UploadProblem, usize)> {
        UploadProblem::ALL
            .into_iter()
            .map(|problem| {
                let count = self.refused.iter().filter(|&&p| p == problem).count();
                (problem, count)
            })
            .filter(|(_, count)| *count > 0)
            .collect()
    }
}

pub const FORM_ERROR_ID: &str = "form-error";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormRefusal<F> {
    pub message: String,
    pub fields: Vec<F>,
}

impl<F: PartialEq> FormRefusal<F> {
    pub fn new(message: String, fields: Vec<F>) -> Self {
        Self { message, fields }
    }

    pub fn marks(refusal: Option<&Self>, field: F, message_id: &'static str) -> FieldMarks {
        let fields = refusal
            .map(|refusal| refusal.fields.as_slice())
            .unwrap_or_default();
        FieldMarks {
            invalid: fields.contains(&field),
            focused: fields.first() == Some(&field),
            message_id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMarks {
    invalid: bool,
    focused: bool,
    message_id: &'static str,
}

impl FieldMarks {
    pub fn aria_invalid(self) -> Option<&'static str> {
        self.invalid.then_some("true")
    }

    pub fn described_by(self) -> Option<&'static str> {
        self.invalid.then_some(self.message_id)
    }

    pub fn autofocus(self) -> bool {
        self.focused
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogNotice {
    BookDeleted,
}

impl CatalogNotice {
    pub fn code(self) -> &'static str {
        match self {
            Self::BookDeleted => "deleted",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::BookDeleted]
            .into_iter()
            .find(|notice| notice.code() == code)
    }
}

#[component]
pub fn ErrorNotice(message: String, #[prop(optional)] id: Option<&'static str>) -> impl IntoView {
    view! {
        <div class="alert alert-error" role="alert" id=id>
            <Icon name=IconName::Warning />
            <span>{message}</span>
        </div>
    }
}

#[component]
pub fn WarningNotice(message: String) -> impl IntoView {
    view! {
        <div class="alert alert-warning" role="status">
            <Icon name=IconName::Warning />
            <span>{message}</span>
        </div>
    }
}

#[component]
pub fn SuccessNotice(message: String) -> impl IntoView {
    view! {
        <div class="alert alert-success" role="status">
            <Icon name=IconName::Check />
            <span>{message}</span>
        </div>
    }
}

pub fn form_error_message(lang: Language, error: &DomainError) -> String {
    match error {
        DomainError::InvalidInput(invalid) => {
            input_problem(*invalid).rejected_save(lang.island_lang())
        }
        _ => lang.form_rejected().to_string(),
    }
}
