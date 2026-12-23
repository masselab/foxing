use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::{DomainError, InputField, InputProblem, InvalidInput};
use serde::Serialize;

pub const SMTP_NOT_CONFIGURED_CODE: &str = "smtp_not_configured";
pub const INVALID_INPUT_CODE: &str = "invalid_input";
pub const UNUSABLE_METADATA_CODE: &str = "unusable_metadata";

#[derive(Serialize)]
pub struct ErrorResponse {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid_input: Option<islands::InvalidInput>,
}

impl ErrorResponse {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            code: None,
            invalid_input: None,
        }
    }

    fn coded(error: impl Into<String>, code: &'static str) -> Self {
        Self {
            code: Some(code),
            ..Self::new(error)
        }
    }
}

pub fn input_field(field: InputField) -> islands::InputField {
    match field {
        InputField::BookTitle => islands::InputField::BookTitle,
        InputField::Author => islands::InputField::Author,
        InputField::BookDescription => islands::InputField::BookDescription,
        InputField::DeviceName => islands::InputField::DeviceName,
        InputField::EmailAddress => islands::InputField::EmailAddress,
        InputField::SenderEmail => islands::InputField::SenderEmail,
        InputField::SmtpHost => islands::InputField::SmtpHost,
        InputField::SmtpPort => islands::InputField::SmtpPort,
        InputField::SmtpUsername => islands::InputField::SmtpUsername,
        InputField::SmtpPassword => islands::InputField::SmtpPassword,
        InputField::Series => islands::InputField::Series,
        InputField::SeriesIndex => islands::InputField::SeriesIndex,
        InputField::Tag => islands::InputField::Tag,
        InputField::Publisher => islands::InputField::Publisher,
        InputField::PublicationDate => islands::InputField::PublicationDate,
        InputField::Language => islands::InputField::Language,
        InputField::Identifier => islands::InputField::Identifier,
        InputField::ShelfName => islands::InputField::ShelfName,
    }
}

pub fn input_problem(invalid: InvalidInput) -> islands::InvalidInput {
    let problem = match invalid.problem {
        InputProblem::Empty => islands::InputProblem::Empty,
        InputProblem::TooLong { max_chars } => islands::InputProblem::TooLong { limit: max_chars },
        InputProblem::ControlCharacters => islands::InputProblem::ControlCharacters,
        InputProblem::Malformed { .. } => islands::InputProblem::Malformed,
    };
    islands::InvalidInput {
        field: input_field(invalid.field),
        problem,
    }
}

pub struct AppError(pub DomainError);

pub fn client_error_status(error: &DomainError) -> Option<StatusCode> {
    match error {
        DomainError::ValidationError(_)
        | DomainError::InvalidInput(_)
        | DomainError::UnsupportedFormat(_) => Some(StatusCode::BAD_REQUEST),
        DomainError::Conflict(_) => Some(StatusCode::CONFLICT),
        DomainError::TooLarge(_) => Some(StatusCode::PAYLOAD_TOO_LARGE),
        DomainError::ExtractionError(_)
        | DomainError::UnusableMetadata(_)
        | DomainError::PluginError(_) => Some(StatusCode::UNPROCESSABLE_ENTITY),
        DomainError::NotFound(_) | DomainError::MisplacedPageAnchor { .. } => {
            Some(StatusCode::NOT_FOUND)
        }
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
            misplaced @ DomainError::MisplacedPageAnchor { .. } => {
                (StatusCode::NOT_FOUND, misplaced.to_string())
            }
            DomainError::ValidationError(msg) => (StatusCode::BAD_REQUEST, msg),
            DomainError::InvalidInput(invalid) => {
                let body = ErrorResponse {
                    invalid_input: Some(input_problem(invalid)),
                    ..ErrorResponse::coded(invalid.to_string(), INVALID_INPUT_CODE)
                };
                return (StatusCode::BAD_REQUEST, Json(body)).into_response();
            }
            DomainError::UnusableMetadata(msg) => {
                let body = ErrorResponse::coded(msg, UNUSABLE_METADATA_CODE);
                return (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response();
            }
            DomainError::UnsupportedFormat(msg) => (
                StatusCode::BAD_REQUEST,
                format!("Unsupported book format: {msg}"),
            ),
            DomainError::SecurityError(msg) => (StatusCode::FORBIDDEN, msg),
            DomainError::AuthenticationError(msg) => (StatusCode::UNAUTHORIZED, msg),
            DomainError::AuthorizationError(msg) => (StatusCode::FORBIDDEN, msg),
            DomainError::ExtractionError(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg),
            DomainError::PluginError(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg),
            DomainError::DeliveryError(msg) => (StatusCode::BAD_GATEWAY, msg),
            upstream @ DomainError::Upstream(_) => (StatusCode::BAD_GATEWAY, upstream.to_string()),
            DomainError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            DomainError::TooLarge(msg) => (StatusCode::PAYLOAD_TOO_LARGE, msg),
            DomainError::IncompleteUpload(msg) => {
                tracing::warn!("client upload did not complete: {msg}");
                (StatusCode::BAD_REQUEST, msg)
            }
            not_configured @ DomainError::SmtpNotConfigured => {
                let body = ErrorResponse::coded(
                    format!("{not_configured}. Configure one under Settings > Email (SMTP): /settings/smtp"),
                    SMTP_NOT_CONFIGURED_CODE,
                );
                return (StatusCode::CONFLICT, Json(body)).into_response();
            }
            throttled @ (DomainError::TooManyAttempts {
                retry_after_seconds,
            }
            | DomainError::RateLimited {
                retry_after_seconds,
            }) => {
                let error = throttled.to_string();
                let mut response = (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(ErrorResponse::new(error)),
                )
                    .into_response();
                response
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
                return response;
            }
            busy @ DomainError::ServiceBusy {
                retry_after_seconds,
            } => {
                let error = busy.to_string();
                let mut response = (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(ErrorResponse::new(error)),
                )
                    .into_response();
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
