use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::DomainError;
use serde::Serialize;

pub const SMTP_NOT_CONFIGURED_CODE: &str = "smtp_not_configured";

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
}

impl ErrorResponse {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            code: None,
        }
    }
}

pub struct AppError(pub DomainError);

pub fn client_error_status(error: &DomainError) -> Option<StatusCode> {
    match error {
        DomainError::ValidationError(_) | DomainError::UnsupportedFormat(_) => {
            Some(StatusCode::BAD_REQUEST)
        }
        DomainError::Conflict(_) => Some(StatusCode::CONFLICT),
        DomainError::TooLarge(_) => Some(StatusCode::PAYLOAD_TOO_LARGE),
        DomainError::ExtractionError(_) | DomainError::DrmError(_) => {
            Some(StatusCode::UNPROCESSABLE_ENTITY)
        }
        DomainError::NotFound(_) => Some(StatusCode::NOT_FOUND),
        _ => None,
    }
}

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
            DomainError::TooLarge(msg) => (StatusCode::PAYLOAD_TOO_LARGE, msg),
            DomainError::IncompleteUpload(msg) => {
                tracing::warn!("client upload did not complete: {msg}");
                (StatusCode::BAD_REQUEST, msg)
            }
            not_configured @ DomainError::SmtpNotConfigured => {
                let body = ErrorResponse {
                    error: format!("{not_configured}. Configure one under Settings > Email (SMTP): /settings/smtp"),
                    code: Some(SMTP_NOT_CONFIGURED_CODE),
                };
                return (StatusCode::CONFLICT, Json(body)).into_response();
            }
            throttled @ DomainError::TooManyAttempts {
                retry_after_seconds,
            } => {
                let error = throttled.to_string();
                let mut response =
                    (StatusCode::TOO_MANY_REQUESTS, Json(ErrorResponse::new(error))).into_response();
                response
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
                return response;
            }
            busy @ DomainError::ServiceBusy {
                retry_after_seconds,
            } => {
                let error = busy.to_string();
                let mut response =
                    (StatusCode::SERVICE_UNAVAILABLE, Json(ErrorResponse::new(error))).into_response();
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

        (status, Json(ErrorResponse::new(message))).into_response()
    }
}
