use crate::error::AppError;
use crate::extract::Checked;
use crate::security::CurrentUser;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use domain::{BookReadingStatus, ReadingStatus};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct ReadingStatusView {
    pub status: Option<ReadingStatus>,
    pub updated_at: Option<DateTime<Utc>>,
}

impl From<Option<BookReadingStatus>> for ReadingStatusView {
    fn from(entry: Option<BookReadingStatus>) -> Self {
        Self {
            status: entry.as_ref().map(|entry| entry.status),
            updated_at: entry.map(|entry| entry.updated_at),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetReadingStatusRequest {
    pub status: ReadingStatus,
}

pub async fn reading_status(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
) -> Result<Json<ReadingStatusView>, AppError> {
    let reader = current.signed_in()?;
    let entry = state
        .track_reading_status_use_case
        .status(&reader, book_id)
        .await?;
    Ok(Json(entry.into()))
}

pub async fn set_reading_status(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
    Checked(Json(request)): Checked<Json<SetReadingStatusRequest>>,
) -> Result<Json<ReadingStatusView>, AppError> {
    let reader = current.signed_in()?;
    let entry = state
        .track_reading_status_use_case
        .set(&reader, book_id, request.status)
        .await?;
    Ok(Json(Some(entry).into()))
}

pub async fn clear_reading_status(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
) -> Result<StatusCode, AppError> {
    let reader = current.signed_in()?;
    state
        .track_reading_status_use_case
        .clear(&reader, book_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
