use crate::components::ImportPage;
use crate::error::AppError;
use crate::i18n::Language;
use crate::state::AppState;
use axum::extract::{Form, Multipart, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse};
use axum::Json;
use domain::CalibreImportReport;
use leptos::prelude::*;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Default)]
pub struct ImportPageQuery {
    pub status: Option<String>,
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct ImportPathRequest {
    pub path: String,
}

fn render_import_html(
    lang: Language,
    status: Option<String>,
    error_msg: Option<String>,
    report: Option<CalibreImportReport>,
) -> Html<String> {
    let rendered_html = view! {
        <ImportPage lang=lang status=status error_msg=error_msg report=report />
    }
    .to_html();
    Html(format!("<!DOCTYPE html>\n{rendered_html}"))
}

pub async fn render_import_page(
    State(_state): State<AppState>,
    Query(query): Query<ImportPageQuery>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    Ok(render_import_html(lang, query.status, query.error, None))
}

pub async fn import_from_path(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    Form(payload): Form<ImportPathRequest>,
) -> Result<impl IntoResponse, AppError> {
    let is_browser = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|accept| accept.contains("text/html"))
        .unwrap_or(true);

    let path_str = payload.path.trim();
    if path_str.is_empty() {
        let err = if lang == Language::Fr {
            "Le chemin de la bibliothèque ne peut pas être vide.".to_string()
        } else {
            "The library path cannot be empty.".to_string()
        };
        if is_browser {
            return Ok(render_import_html(lang, Some("error".into()), Some(err), None).into_response());
        } else {
            return Err(domain::DomainError::ValidationError(err).into());
        }
    }

    match state
        .import_calibre_use_case
        .import_from_path(Path::new(path_str))
        .await
    {
        Ok(report) => {
            if is_browser {
                Ok(render_import_html(lang, Some("success".into()), None, Some(report)).into_response())
            } else {
                Ok(Json(report).into_response())
            }
        }
        Err(e) => {
            if is_browser {
                Ok(render_import_html(lang, Some("error".into()), Some(e.to_string()), None).into_response())
            } else {
                Err(e.into())
            }
        }
    }
}

pub async fn import_from_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, AppError> {
    let is_browser = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|accept| accept.contains("text/html"))
        .unwrap_or(true);

    let mut file_bytes = Vec::new();
    let mut file_name = String::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| domain::DomainError::ValidationError(format!("Invalid multipart payload: {e}")))?
    {
        let name = field.name().unwrap_or_default().to_string();
        if name == "file" || field.file_name().is_some() {
            if let Some(fname) = field.file_name() {
                file_name = fname.to_string();
            }
            let bytes = field
                .bytes()
                .await
                .map_err(|e| domain::DomainError::ValidationError(format!("Failed to read uploaded file: {e}")))?;
            file_bytes = bytes.to_vec();
            break;
        }
    }

    if file_bytes.is_empty() {
        let err = if lang == Language::Fr {
            "Aucun fichier fourni ou fichier vide.".to_string()
        } else {
            "No file provided or file is empty.".to_string()
        };
        if is_browser {
            return Ok(render_import_html(lang, Some("error".into()), Some(err), None).into_response());
        } else {
            return Err(domain::DomainError::ValidationError(err).into());
        }
    }

    let is_zip = file_name.ends_with(".zip")
        || (file_bytes.len() >= 4 && &file_bytes[..4] == b"PK\x03\x04");

    let result = if is_zip {
        state
            .import_calibre_use_case
            .import_from_archive(&file_bytes)
            .await
    } else {
        state
            .import_calibre_use_case
            .import_from_db_file(&file_bytes)
            .await
    };

    match result {
        Ok(report) => {
            if is_browser {
                Ok(render_import_html(lang, Some("success".into()), None, Some(report)).into_response())
            } else {
                Ok((StatusCode::CREATED, Json(report)).into_response())
            }
        }
        Err(e) => {
            if is_browser {
                Ok(render_import_html(lang, Some("error".into()), Some(e.to_string()), None).into_response())
            } else {
                Err(e.into())
            }
        }
    }
}
