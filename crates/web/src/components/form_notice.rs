use crate::error::input_problem;
use crate::i18n::Language;
use domain::DomainError;
use islands::{Icon, IconName};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadProblem {
    Duplicate,
    Unreadable,
    Unsupported,
    Invalid,
    UnusableMetadata,
}

impl UploadProblem {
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
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [
            Self::Duplicate,
            Self::Unreadable,
            Self::Unsupported,
            Self::Invalid,
            Self::UnusableMetadata,
        ]
        .into_iter()
        .find(|problem| problem.code() == code)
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
