use crate::error::AppError;
use crate::i18n::Language;
use axum::extract::Query;
use axum::http::header::SET_COOKIE;
use axum::http::HeaderValue;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct LanguageQuery {
    pub lang: Option<String>,
    pub return_to: Option<String>,
}

pub async fn handle_set_language(
    Query(query): Query<LanguageQuery>,
) -> Result<Response, AppError> {
    let return_target = query
        .return_to
        .filter(|t| t.starts_with('/') && !t.starts_with("//"))
        .unwrap_or_else(|| "/".to_string());

    let lang_str = match query.lang.as_deref().and_then(Language::from_code) {
        Some(l) => l.as_str(),
        None => "fr",
    };

    let cookie_val = format!("calibre_lang={lang_str}; Path=/; Max-Age=31536000; SameSite=Lax");
    let mut response = Redirect::to(&return_target).into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
        response.headers_mut().insert(SET_COOKIE, hv);
    }
    Ok(response)
}
