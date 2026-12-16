use crate::state::AppState;
use application::KoreaderProgressUpdate;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::{DomainError, KoreaderDocument, KoreaderProgress, User};
use serde::Deserialize;
use serde_json::json;

pub const KOSYNC_PATH: &str = "/kosync";

const AUTH_USER_HEADER: &str = "x-auth-user";
const AUTH_KEY_HEADER: &str = "x-auth-key";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KosyncError {
    Internal,
    Unauthorized,
    InvalidFields,
    DocumentMissing,
    RegistrationDisabled,
    DocumentNotServable,
    TooManyDocuments,
}

impl KosyncError {
    fn parts(self) -> (StatusCode, u16, &'static str) {
        match self {
            Self::Internal => (StatusCode::BAD_GATEWAY, 2000, "Unknown server error."),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, 2001, "Unauthorized"),
            Self::InvalidFields => (StatusCode::FORBIDDEN, 2003, "Invalid request"),
            Self::DocumentMissing => (
                StatusCode::FORBIDDEN,
                2004,
                "Field 'document' not provided.",
            ),
            Self::RegistrationDisabled => (
                StatusCode::PAYMENT_REQUIRED,
                2005,
                "User registration is disabled. Create an app password on your Foxing account page, then log in with it.",
            ),
            Self::DocumentNotServable => (
                StatusCode::FORBIDDEN,
                2007,
                "Field 'document' contains characters the read route cannot serve.",
            ),
            Self::TooManyDocuments => (
                StatusCode::FORBIDDEN,
                2003,
                "This account keeps the position of too many documents.",
            ),
        }
    }
}

impl IntoResponse for KosyncError {
    fn into_response(self) -> Response {
        let (status, code, message) = self.parts();
        (status, Json(json!({ "code": code, "message": message }))).into_response()
    }
}

impl From<DomainError> for KosyncError {
    fn from(error: DomainError) -> Self {
        match error {
            DomainError::ValidationError(_) => Self::InvalidFields,
            DomainError::Conflict(_) => Self::TooManyDocuments,
            other => {
                tracing::error!("KOReader sync failed: {other}");
                Self::Internal
            }
        }
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
}

async fn authorized_reader(state: &AppState, headers: &HeaderMap) -> Result<User, KosyncError> {
    let (Some(username), Some(key)) = (
        header(headers, AUTH_USER_HEADER),
        header(headers, AUTH_KEY_HEADER),
    ) else {
        return Err(KosyncError::Unauthorized);
    };
    state
        .manage_app_passwords_use_case
        .authenticate_koreader(username, key)
        .await?
        .ok_or(KosyncError::Unauthorized)
}

fn uncached(body: serde_json::Value) -> Response {
    ([(CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

pub async fn create_user() -> KosyncError {
    KosyncError::RegistrationDisabled
}

pub async fn authorize(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, KosyncError> {
    authorized_reader(&state, &headers).await?;
    Ok(uncached(json!({ "authorized": "OK" })))
}

pub async fn healthcheck() -> Json<serde_json::Value> {
    Json(json!({ "state": "OK" }))
}

#[derive(Deserialize)]
pub struct ProgressPush {
    document: Option<String>,
    progress: Option<String>,
    percentage: Option<f64>,
    device: Option<String>,
    device_id: Option<String>,
}

pub async fn push_progress(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<ProgressPush>, JsonRejection>,
) -> Result<Response, KosyncError> {
    let reader = authorized_reader(&state, &headers).await?;
    let Json(push) = body.map_err(|_| KosyncError::InvalidFields)?;
    let document = push
        .document
        .filter(|document| !document.is_empty())
        .ok_or(KosyncError::DocumentMissing)?;
    let document = KoreaderDocument::parse(&document).ok_or(KosyncError::DocumentNotServable)?;
    let (Some(progress), Some(percentage), Some(device)) =
        (push.progress, push.percentage, push.device)
    else {
        return Err(KosyncError::InvalidFields);
    };
    let saved = state
        .sync_koreader_progress_use_case
        .push(
            &reader,
            KoreaderProgressUpdate {
                document,
                progress,
                percentage,
                device,
                device_id: push.device_id.filter(|id| !id.is_empty()),
            },
        )
        .await?;
    Ok(uncached(json!({
        "document": saved.document.as_str(),
        "timestamp": saved.updated_at.timestamp(),
    })))
}

fn progress_body(progress: &KoreaderProgress) -> serde_json::Value {
    let mut body = json!({
        "document": progress.document.as_str(),
        "progress": progress.progress,
        "percentage": progress.percentage,
        "device": progress.device,
        "timestamp": progress.updated_at.timestamp(),
    });
    if let Some(device_id) = &progress.device_id {
        body["device_id"] = json!(device_id);
    }
    body
}

pub async fn pull_progress(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(document): Path<String>,
) -> Result<Response, KosyncError> {
    let reader = authorized_reader(&state, &headers).await?;
    let document = KoreaderDocument::parse(&document).ok_or(KosyncError::DocumentMissing)?;
    let saved = state
        .sync_koreader_progress_use_case
        .pull(&reader, &document)
        .await?;
    Ok(uncached(
        saved.as_ref().map_or_else(|| json!({}), progress_body),
    ))
}
