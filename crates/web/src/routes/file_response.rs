use crate::error::AppError;
use crate::state::AppState;
use axum::body::Body;
use axum::http::header::{
    ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use domain::{BookFile, BookFormat, DomainError};
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Attachment,
    Inline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeRequest {
    Full,
    Partial { start: u64, end_inclusive: u64 },
    Unsatisfiable,
}

pub fn parse_range(header: Option<&str>, total: u64) -> RangeRequest {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return RangeRequest::Full;
    };
    if spec.contains(',') || total == 0 {
        return RangeRequest::Full;
    }
    let Some((raw_start, raw_end)) = spec.split_once('-') else {
        return RangeRequest::Unsatisfiable;
    };
    let last = total - 1;
    let bounds = match (raw_start.trim(), raw_end.trim()) {
        ("", suffix) => suffix
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .map(|n| (total.saturating_sub(n), last)),
        (start, "") => start.parse::<u64>().ok().map(|s| (s, last)),
        (start, end) => match (start.parse::<u64>(), end.parse::<u64>()) {
            (Ok(s), Ok(e)) if s <= e => Some((s, e.min(last))),
            _ => None,
        },
    };
    match bounds {
        Some((start, end_inclusive)) if start <= last => RangeRequest::Partial {
            start,
            end_inclusive,
        },
        _ => RangeRequest::Unsatisfiable,
    }
}

pub fn content_range(start: u64, end_inclusive: u64, total: u64) -> Result<HeaderValue, DomainError> {
    HeaderValue::from_str(&format!("bytes {start}-{end_inclusive}/{total}"))
        .map_err(|e| DomainError::Internal(format!("Invalid Content-Range: {e}")))
}

pub fn unsatisfiable_range(total: u64) -> Result<Response, AppError> {
    let mut headers = HeaderMap::new();
    headers.insert(
        CONTENT_RANGE,
        HeaderValue::from_str(&format!("bytes */{total}"))
            .map_err(|e| DomainError::Internal(format!("Invalid Content-Range: {e}")))?,
    );
    Ok((StatusCode::RANGE_NOT_SATISFIABLE, headers).into_response())
}

pub fn content_disposition(
    disposition: Disposition,
    filename: &str,
) -> Result<HeaderValue, DomainError> {
    let kind = match disposition {
        Disposition::Attachment => "attachment",
        Disposition::Inline => "inline",
    };
    let ascii_fallback: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = filename
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect();
    HeaderValue::from_str(&format!(
        "{kind}; filename=\"{ascii_fallback}\"; filename*=UTF-8''{encoded}"
    ))
    .map_err(|e| DomainError::ValidationError(format!("Invalid download file name: {e}")))
}

fn mime_for(format: BookFormat) -> &'static str {
    match format {
        BookFormat::Epub => "application/epub+zip",
        BookFormat::Pdf => "application/pdf",
    }
}

fn file_name(book_file: &BookFile) -> Result<&str, DomainError> {
    Path::new(&book_file.file_path)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            DomainError::Internal(format!(
                "Stored path '{}' has no file name",
                book_file.file_path
            ))
        })
}

pub async fn book_file_response(
    state: &AppState,
    file_id: Uuid,
    disposition: Disposition,
    request_headers: &HeaderMap,
) -> Result<Response, AppError> {
    let book_file = state.download_use_case.describe(file_id).await?;
    let total = book_file.size_bytes;

    let mut headers = HeaderMap::new();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(mime_for(book_file.format)),
    );
    headers.insert(
        CONTENT_DISPOSITION,
        content_disposition(disposition, file_name(&book_file)?)?,
    );
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));

    let range_header = request_headers
        .get(RANGE)
        .and_then(|value| value.to_str().ok());
    match parse_range(range_header, total) {
        RangeRequest::Full => {
            let (_, stream) = state.download_use_case.execute(file_id).await?;
            headers.insert(CONTENT_LENGTH, HeaderValue::from(total));
            Ok((StatusCode::OK, headers, Body::from_stream(stream)).into_response())
        }
        RangeRequest::Partial {
            start,
            end_inclusive,
        } => {
            let length = end_inclusive - start + 1;
            let stream = state
                .download_use_case
                .execute_range(&book_file, start, length)
                .await?;
            headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
            headers.insert(CONTENT_RANGE, content_range(start, end_inclusive, total)?);
            Ok((
                StatusCode::PARTIAL_CONTENT,
                headers,
                Body::from_stream(stream),
            )
                .into_response())
        }
        RangeRequest::Unsatisfiable => unsatisfiable_range(total),
    }
}
