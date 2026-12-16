use crate::error::AppError;
use crate::extract::Checked;
use crate::security::CurrentUser;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use domain::{Bookmark, ChapterLocator, DomainError, ReadingProgress};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct ProgressView {
    pub percentage: f64,
    pub chapter: Option<u32>,
    pub chapter_progress: Option<f64>,
    pub updated_at: DateTime<Utc>,
}

impl From<ReadingProgress> for ProgressView {
    fn from(progress: ReadingProgress) -> Self {
        Self {
            percentage: progress.percentage,
            chapter: progress.locator.map(|locator| locator.chapter),
            chapter_progress: progress.locator.map(|locator| locator.progress),
            updated_at: progress.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveProgressRequest {
    pub chapter: Option<u32>,
    pub chapter_progress: Option<f64>,
    pub percentage: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct BookmarkView {
    pub id: Uuid,
    pub chapter: u32,
    pub chapter_progress: f64,
    pub label: String,
    pub created_at: DateTime<Utc>,
}

impl From<Bookmark> for BookmarkView {
    fn from(bookmark: Bookmark) -> Self {
        Self {
            id: bookmark.id,
            chapter: bookmark.locator.chapter,
            chapter_progress: bookmark.locator.progress,
            label: bookmark.label,
            created_at: bookmark.created_at,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddBookmarkRequest {
    pub chapter: u32,
    pub chapter_progress: f64,
    pub label: String,
}

fn requested_locator(
    chapter: Option<u32>,
    progress: Option<f64>,
) -> Result<Option<ChapterLocator>, DomainError> {
    match (chapter, progress) {
        (Some(chapter), Some(progress)) => ChapterLocator::new(chapter, progress).map(Some),
        (None, None) => Ok(None),
        _ => Err(DomainError::ValidationError(
            "Send chapter and chapter_progress together".to_string(),
        )),
    }
}

fn uncached<T: IntoResponse>(body: T) -> Response {
    ([(CACHE_CONTROL, "no-store")], body).into_response()
}

pub async fn reading_progress(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
) -> Result<Response, AppError> {
    let reader = current.signed_in()?;
    let progress = state
        .track_reading_use_case
        .progress(&reader, file_id)
        .await?;
    Ok(uncached(Json(progress.map(ProgressView::from))))
}

pub async fn save_reading_progress(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
    Checked(Json(request)): Checked<Json<SaveProgressRequest>>,
) -> Result<Json<ProgressView>, AppError> {
    let reader = current.signed_in()?;
    let locator = requested_locator(request.chapter, request.chapter_progress)?;
    let progress = state
        .track_reading_use_case
        .save_progress(&reader, file_id, locator, request.percentage)
        .await?;
    Ok(Json(progress.into()))
}

pub async fn list_bookmarks(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
) -> Result<Response, AppError> {
    let reader = current.signed_in()?;
    let bookmarks = state
        .track_reading_use_case
        .bookmarks(&reader, file_id)
        .await?;
    let views: Vec<BookmarkView> = bookmarks.into_iter().map(BookmarkView::from).collect();
    Ok(uncached(Json(views)))
}

pub async fn add_bookmark(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
    Checked(Json(request)): Checked<Json<AddBookmarkRequest>>,
) -> Result<Response, AppError> {
    let reader = current.signed_in()?;
    let locator = ChapterLocator::new(request.chapter, request.chapter_progress)?;
    let bookmark = state
        .track_reading_use_case
        .add_bookmark(&reader, file_id, locator, &request.label)
        .await?;
    Ok((StatusCode::CREATED, Json(BookmarkView::from(bookmark))).into_response())
}

pub async fn delete_bookmark(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<StatusCode, AppError> {
    let reader = current.signed_in()?;
    state
        .track_reading_use_case
        .delete_bookmark(&reader, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
