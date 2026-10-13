use crate::error::input_problem;
use crate::i18n::Language;
use domain::DomainError;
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
            DomainError::ExtractionError(_) | DomainError::DrmError(_) => Some(Self::Unreadable),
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

#[component]
pub fn ErrorNotice(message: String) -> impl IntoView {
    view! {
        <div class="alert alert-error" role="alert">
            <span aria-hidden="true">"❌"</span>
            <span>{message}</span>
        </div>
    }
}

pub fn form_error_message(lang: Language, error: &DomainError) -> String {
    match error {
        DomainError::InvalidInput(invalid) => input_problem(*invalid).rejected_save(lang.island_lang()),
        _ => lang.form_rejected().to_string(),
    }
}
