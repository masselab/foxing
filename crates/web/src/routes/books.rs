use crate::error::AppError;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use domain::{BookFormat, DomainError};
use futures_util::{StreamExt, TryStreamExt};
use serde::Deserialize;
use std::io;
use std::path::Path as FilePath;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

pub async fn list_or_search_books(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> Result<impl IntoResponse, AppError> {
    let books = state.search_books_use_case.execute(params.q).await?;
    Ok(Json(books))
}

pub async fn upload_book(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, AppError> {
    let field = multipart
        .next_field()
        .await
        .map_err(|e| DomainError::ValidationError(format!("Invalid multipart payload: {e}")))?
        .ok_or_else(|| DomainError::ValidationError("No file was uploaded in the request".to_string()))?;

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

    let summary = state.upload_use_case.execute(format, byte_stream).await?;

    Ok((StatusCode::CREATED, Json(summary)))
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
    let book = state
        .book_repo
        .get_by_id(book_id)
        .await?
        .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;

    let cover_path = book
        .cover_path
        .ok_or_else(|| DomainError::NotFound("Book has no cover image".to_string()))?;

    let stream = state.file_storage.get_file_stream(&cover_path).await?;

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
