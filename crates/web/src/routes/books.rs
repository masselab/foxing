use crate::error::AppError;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum::Json;
use domain::{BookFormat, BookSortOrder, DomainError};
use futures_util::{StreamExt, TryStreamExt};
use serde::Deserialize;
use std::io;
use std::path::Path as FilePath;
use uuid::Uuid;

#[derive(Deserialize, Debug, Default, Clone)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub format: Option<String>,
    pub sort: Option<String>,
}

pub async fn list_or_search_books(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> Result<impl IntoResponse, AppError> {
    let format_filter = match &params.format {
        Some(f) if !f.trim().is_empty() && f != "all" => Some(BookFormat::from_extension(f)?),
        _ => None,
    };
    let sort_order = match &params.sort {
        Some(s) if !s.trim().is_empty() => Some(BookSortOrder::from_str_opt(s)?),
        _ => None,
    };
    let books = state
        .search_books_use_case
        .execute(params.q, format_filter, sort_order)
        .await?;
    Ok(Json(books))
}

pub async fn upload_book(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, AppError> {
    let field = loop {
        match multipart
            .next_field()
            .await
            .map_err(|e| DomainError::ValidationError(format!("Invalid multipart payload: {e}")))?
        {
            Some(field) => {
                let name = field.name().unwrap_or_default().to_string();
                if name == "file" || field.file_name().is_some() {
                    break field;
                }
            }
            None => {
                return Err(DomainError::ValidationError(
                    "No file was uploaded in the request".to_string(),
                )
                .into());
            }
        }
    };

    let filename = field
        .file_name()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            DomainError::ValidationError("Uploaded multipart field has no filename".to_string())
        })?;

    let extension = FilePath::new(&filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| {
            DomainError::ValidationError(format!("File '{filename}' must have an extension"))
        })?;

    let format = BookFormat::from_extension(extension)?;

    let byte_stream = field
        .map_err(|e| io::Error::other(e.to_string()))
        .boxed();

    let summary = state
        .upload_use_case
        .execute(format, byte_stream, Some(filename))
        .await?;

    let is_browser_form = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|accept| accept.contains("text/html"))
        .unwrap_or(false);

    if is_browser_form {
        Ok(axum::response::Redirect::to("/").into_response())
    } else {
        Ok((StatusCode::CREATED, Json(summary)).into_response())
    }
}

pub async fn download_book_file(
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let (book_file, stream) = state.download_use_case.execute(file_id).await?;

    let filename = FilePath::new(&book_file.file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("book.bin");

    let mime = match book_file.format {
        BookFormat::Epub => "application/epub+zip",
        BookFormat::Pdf => "application/pdf",
    };

    let safe_filename = filename.replace('"', "\\\"");
    let mut headers = HeaderMap::new();
    if let Ok(val) = mime.parse() {
        headers.insert(CONTENT_TYPE, val);
    }
    if let Ok(val) = format!("attachment; filename=\"{safe_filename}\"").parse() {
        headers.insert(CONTENT_DISPOSITION, val);
    }
    if let Ok(val) = book_file.size_bytes.to_string().parse() {
        headers.insert(CONTENT_LENGTH, val);
    }

    let body = Body::from_stream(stream);
    Ok((headers, body))
}

pub async fn get_book_cover(
    State(state): State<AppState>,
    Path(book_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let (cover_path, stream) = state.get_book_cover_use_case.execute(book_id).await?;

    let mime = if cover_path.ends_with(".png") {
        "image/png"
    } else if cover_path.ends_with(".webp") {
        "image/webp"
    } else {
        "image/jpeg"
    };

    let mut headers = HeaderMap::new();
    if let Ok(val) = mime.parse() {
        headers.insert(CONTENT_TYPE, val);
    }

    let body = Body::from_stream(stream);
    Ok((headers, body))
}

pub async fn stream_book_file(
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let (book_file, stream) = state.download_use_case.execute(file_id).await?;

    let filename = FilePath::new(&book_file.file_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("book.bin");

    let mime = match book_file.format {
        BookFormat::Epub => "application/epub+zip",
        BookFormat::Pdf => "application/pdf",
    };

    let safe_filename = filename.replace('"', "\\\"");
    let mut headers = HeaderMap::new();
    if let Ok(val) = mime.parse() {
        headers.insert(CONTENT_TYPE, val);
    }
    if let Ok(val) = format!("inline; filename=\"{safe_filename}\"").parse() {
        headers.insert(CONTENT_DISPOSITION, val);
    }
    if let Ok(val) = book_file.size_bytes.to_string().parse() {
        headers.insert(CONTENT_LENGTH, val);
    }

    let body = Body::from_stream(stream);
    Ok((headers, body))
}

pub async fn read_book_chapter(
    State(state): State<AppState>,
    Path((file_id, page)): Path<(Uuid, usize)>,
) -> Result<impl IntoResponse, AppError> {
    let chapter = state.read_book_chapter_use_case.execute(file_id, page).await?;
    Ok(Json(chapter))
}

pub async fn compress_book(
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let summary = state.compress_book_use_case.execute(file_id).await?;
    Ok(Json(summary))
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateBookMetadataRequest {
    pub title: String,
    pub author_name: String,
    pub description: Option<String>,
}

pub async fn update_book_metadata(
    State(state): State<AppState>,
    Path(book_id): Path<Uuid>,
    Json(payload): Json<UpdateBookMetadataRequest>,
) -> Result<impl IntoResponse, AppError> {
    let updated = state
        .update_book_metadata_use_case
        .execute(
            book_id,
            payload.title,
            payload.author_name,
            payload.description,
        )
        .await?;
    Ok(Json(updated))
}

#[derive(Debug, serde::Deserialize)]
pub struct SendToDeviceRequest {
    pub recipient_email: String,
}

pub async fn send_book_to_device(
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
    Json(payload): Json<SendToDeviceRequest>,
) -> Result<impl IntoResponse, AppError> {
    let summary = state
        .send_book_to_device_use_case
        .execute(file_id, &payload.recipient_email)
        .await?;
    Ok(Json(summary))
}

pub async fn get_book_chapter_html(
    State(state): State<AppState>,
    Path((file_id, page)): Path<(Uuid, usize)>,
) -> Result<impl IntoResponse, AppError> {
    let chapter = state.read_book_chapter_use_case.execute(file_id, page).await?;

    if let Some(path) = chapter.chapter_path {
        let clean_path = path.trim_start_matches('/');
        let redirect_url = format!("/api/books/{file_id}/content/{clean_path}");
        return Ok(Redirect::temporary(&redirect_url).into_response());
    }

    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    Ok((headers, chapter.html_content).into_response())
}

pub async fn get_book_content_resource(
    State(state): State<AppState>,
    Path((file_id, raw_path)): Path<(Uuid, String)>,
) -> Result<impl IntoResponse, AppError> {
    let (bytes, mime) = state
        .get_book_resource_use_case
        .execute(file_id, &raw_path)
        .await?;

    let mut headers = HeaderMap::new();
    if let Ok(val) = mime.parse() {
        headers.insert(CONTENT_TYPE, val);
    }
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));

    Ok((headers, bytes))
}


