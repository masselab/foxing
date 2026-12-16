use crate::invalid_input::InvalidInput;
use crate::online_metadata::UpstreamFailure;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DomainError {
    #[error("Database error: {0}")]
    RepositoryError(String),

    #[error("File storage error: {0}")]
    StorageError(String),

    #[error("Metadata extraction failed: {0}")]
    ExtractionError(String),

    #[error("Unsupported book format: {0}")]
    UnsupportedFormat(String),

    #[error("Entity not found: {0}")]
    NotFound(String),

    #[error("The page anchor lies on page {page}")]
    MisplacedPageAnchor { page: u32 },

    #[error("Security violation: {0}")]
    SecurityError(String),

    #[error("Validation error: {0}")]
    ValidationError(String),

    #[error("Validation error: {0}")]
    InvalidInput(InvalidInput),

    #[error("Metadata extraction failed: {0}")]
    UnusableMetadata(String),

    #[error("Plugin error: {0}")]
    PluginError(String),

    #[error("Authentication failed: {0}")]
    AuthenticationError(String),

    #[error("Authorization forbidden: {0}")]
    AuthorizationError(String),

    #[error("Delivery error: {0}")]
    DeliveryError(String),

    #[error("Incomplete upload: {0}")]
    IncompleteUpload(String),

    #[error("No SMTP server is configured")]
    SmtpNotConfigured,

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Too large: {0}")]
    TooLarge(String),

    #[error("Too many failed attempts, retry in {retry_after_seconds} seconds")]
    TooManyAttempts { retry_after_seconds: u64 },

    #[error("Too many requests, retry in {retry_after_seconds} seconds")]
    RateLimited { retry_after_seconds: u64 },

    #[error("The server is busy, retry in {retry_after_seconds} seconds")]
    ServiceBusy { retry_after_seconds: u64 },

    #[error("Online lookup failed: {0}")]
    Upstream(UpstreamFailure),

    #[error("Internal error: {0}")]
    Internal(String),
}
