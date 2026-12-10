use crate::components::ImportPage;
use crate::error::{client_error_status, AppError};
use crate::extract::{Checked, RejectedInput};
use crate::i18n::{ImportProblem, Language};
use crate::security::prefers_html;
use crate::state::AppState;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Multipart, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::response::{Html, IntoResponse};
use axum::Json;
use domain::{CalibreImportReport, DomainError};
use futures_util::{stream, StreamExt, TryStreamExt};
use leptos::prelude::*;
use serde::Deserialize;
use std::io;
use std::path::Path;

fn interrupted_upload(error: axum::extract::multipart::MultipartError) -> domain::DomainError {
    domain::DomainError::IncompleteUpload(format!("Upload was interrupted: {error}"))
}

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
    Html(rendered_html)
}

fn import_error_page(lang: Language, error: DomainError) -> Result<Response, AppError> {
    let status = match &error {
        DomainError::AuthorizationError(_) | DomainError::SecurityError(_) => {
            Some(StatusCode::FORBIDDEN)
        }
        other => client_error_status(other),
    };
    let Some(status) = status else {
        return Err(error.into());
    };
    let problem = match &error {
        DomainError::AuthorizationError(_) => ImportProblem::PathImportDisabled,
        DomainError::SecurityError(_) => ImportProblem::OutsideImportRoot,
        DomainError::NotFound(_) => ImportProblem::NotFound,
        DomainError::ValidationError(_)
        | DomainError::ExtractionError(_)
        | DomainError::UnusableMetadata(_) => ImportProblem::NotACalibreLibrary,
        DomainError::TooLarge(_) => ImportProblem::TooLarge,
        _ => ImportProblem::Refused,
    };
    let message = lang.import_failed(problem);
    Ok((
        status,
        render_import_html(lang, Some("error".into()), Some(message), None),
    )
        .into_response())
}

pub async fn render_import_page(
    State(_state): State<AppState>,
    Checked(Query(query)): Checked<Query<ImportPageQuery>>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    Ok(render_import_html(lang, query.status, query.error, None))
}

pub async fn import_from_path(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    form: Result<Form<ImportPathRequest>, FormRejection>,
) -> Result<Response, AppError> {
    let is_browser = prefers_html(&headers);
    let payload = match form {
        Ok(Form(payload)) => payload,
        Err(_) if is_browser => {
            let message = lang.form_incomplete().to_string();
            return Ok((
                StatusCode::BAD_REQUEST,
                render_import_html(lang, Some("error".into()), Some(message), None),
            )
                .into_response());
        }
        Err(rejection) => return Ok(RejectedInput::from_rejection(rejection).into_response()),
    };

    let path_str = payload.path.trim();
    if path_str.is_empty() {
        let err = if lang == Language::Fr {
            "Le chemin de la bibliothèque ne peut pas être vide.".to_string()
        } else {
            "The library path cannot be empty.".to_string()
        };
        if is_browser {
            return Ok((
                StatusCode::BAD_REQUEST,
                render_import_html(lang, Some("error".into()), Some(err), None),
            )
                .into_response());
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
                Ok(
                    render_import_html(lang, Some("success".into()), None, Some(report))
                        .into_response(),
                )
            } else {
                Ok(Json(report).into_response())
            }
        }
        Err(e) if is_browser => import_error_page(lang, e),
        Err(e) => Err(e.into()),
    }
}

pub async fn import_from_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    Checked(mut multipart): Checked<Multipart>,
) -> Result<impl IntoResponse, AppError> {
    let is_browser = prefers_html(&headers);

    let mut upload = loop {
        match multipart.next_field().await.map_err(|e| {
            domain::DomainError::ValidationError(format!("Invalid multipart payload: {e}"))
        })? {
            Some(field) if field.name() == Some("file") || field.file_name().is_some() => {
                break Some(field)
            }
            Some(_) => continue,
            None => break None,
        }
    };

    let first_chunk = match upload.as_mut() {
        Some(field) => field.chunk().await.map_err(interrupted_upload)?,
        None => None,
    };
    let (Some(field), Some(first_chunk)) = (upload, first_chunk) else {
        let err = if lang == Language::Fr {
            "Aucun fichier fourni ou fichier vide.".to_string()
        } else {
            "No file provided or file is empty.".to_string()
        };
        if is_browser {
            return Ok((
                StatusCode::BAD_REQUEST,
                render_import_html(lang, Some("error".into()), Some(err), None),
            )
                .into_response());
        } else {
            return Err(domain::DomainError::ValidationError(err).into());
        }
    };

    let file_name = field.file_name().unwrap_or_default().to_string();
    let upload_stream = stream::once(async move { Ok(first_chunk) })
        .chain(field.map_err(|e| io::Error::new(io::ErrorKind::ConnectionAborted, e.to_string())))
        .boxed();
    let result = state
        .import_calibre_use_case
        .import_from_upload(&file_name, upload_stream)
        .await;

    match result {
        Ok(report) => {
            if is_browser {
                Ok(
                    render_import_html(lang, Some("success".into()), None, Some(report))
                        .into_response(),
                )
            } else {
                Ok((StatusCode::CREATED, Json(report)).into_response())
            }
        }
        Err(e) if is_browser => import_error_page(lang, e),
        Err(e) => Err(e.into()),
    }
}
