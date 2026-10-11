use crate::i18n::Language;
use domain::DomainError;
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadProblem {
    Duplicate,
    Unreadable,
    Unsupported,
    Invalid,
}

impl UploadProblem {
    pub fn from_error(error: &DomainError) -> Option<Self> {
        match error {
            DomainError::Conflict(_) => Some(Self::Duplicate),
            DomainError::ExtractionError(_) | DomainError::DrmError(_) => Some(Self::Unreadable),
            DomainError::UnsupportedFormat(_) => Some(Self::Unsupported),
            DomainError::ValidationError(_) => Some(Self::Invalid),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Duplicate => "duplicate",
            Self::Unreadable => "unreadable",
            Self::Unsupported => "unsupported",
            Self::Invalid => "invalid",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Duplicate, Self::Unreadable, Self::Unsupported, Self::Invalid]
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

pub fn form_error_detail(lang: Language, error: &DomainError) -> String {
    let detail = match error {
        DomainError::ValidationError(message)
        | DomainError::Conflict(message)
        | DomainError::NotFound(message) => message.clone(),
        other => other.to_string(),
    };
    lang.form_rejected(&detail)
}
