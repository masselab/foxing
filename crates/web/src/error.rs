use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::DomainError;
use serde::Serialize;

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

pub struct AppError(pub DomainError);

impl From<DomainError> for AppError {
    fn from(err: DomainError) -> Self {
        AppError(err)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self.0 {
            DomainError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            DomainError::ValidationError(msg) => (StatusCode::BAD_REQUEST, msg),
            DomainError::UnsupportedFormat(msg) => (
                StatusCode::BAD_REQUEST,
                format!("Unsupported book format: {msg}"),
            ),
            DomainError::SecurityError(msg) => (StatusCode::FORBIDDEN, msg),
            DomainError::AuthenticationError(msg) => (StatusCode::UNAUTHORIZED, msg),
            DomainError::AuthorizationError(msg) => (StatusCode::FORBIDDEN, msg),
            DomainError::ExtractionError(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg),
            DomainError::DrmError(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg),
            DomainError::DeliveryError(msg) => (StatusCode::BAD_GATEWAY, msg),
            DomainError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            DomainError::IncompleteUpload(msg) => {
                tracing::warn!("client upload did not complete: {msg}");
                (StatusCode::BAD_REQUEST, msg)
            }
            throttled @ DomainError::TooManyAttempts {
                retry_after_seconds,
            } => {
                let error = throttled.to_string();
                let mut response =
                    (StatusCode::TOO_MANY_REQUESTS, Json(ErrorResponse { error })).into_response();
                response
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
                return response;
            }
            server_fault @ (DomainError::RepositoryError(_)
            | DomainError::StorageError(_)
            | DomainError::Internal(_)) => {
                tracing::error!("request failed: {server_fault}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_string(),
                )
            }
        };

        (status, Json(ErrorResponse { error: message })).into_response()
    }
}
