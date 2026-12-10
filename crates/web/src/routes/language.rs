use crate::error::AppError;
use crate::extract::Checked;
use crate::i18n::Language;
use crate::security::is_safe_redirect_target;
use axum::extract::Query;
use axum::http::header::SET_COOKIE;
use axum::http::HeaderValue;
use axum::response::{IntoResponse, Redirect, Response};
use domain::DomainError;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct LanguageQuery {
    pub lang: Option<String>,
    pub return_to: Option<String>,
}

pub async fn handle_set_language(
    Checked(Query(query)): Checked<Query<LanguageQuery>>,
) -> Result<Response, AppError> {
    let return_target = query
        .return_to
        .filter(|target| is_safe_redirect_target(target))
        .unwrap_or_else(|| "/".to_string());

    let requested = query.lang.unwrap_or_default();
    let language = Language::from_code(&requested).ok_or_else(|| {
        DomainError::ValidationError(format!("Unsupported language code '{requested}'"))
    })?;

    let cookie = format!(
        "foxing_lang={}; Path=/; Max-Age=31536000; SameSite=Lax",
        language.as_str()
    );
    let cookie = HeaderValue::from_str(&cookie)
        .map_err(|e| DomainError::ValidationError(format!("Invalid language cookie: {e}")))?;
    let mut response = Redirect::to(&return_target).into_response();
    response.headers_mut().insert(SET_COOKIE, cookie);
    Ok(response)
}
