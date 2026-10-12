use crate::extract::Checked;
use crate::error::{AppError, ErrorResponse};
use crate::routes::file_response::{content_range, parse_range, unsatisfiable_range, RangeRequest};
use crate::security::percent_encode_path;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_ORIGIN, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, RANGE, REFERRER_POLICY, RETRY_AFTER, WWW_AUTHENTICATE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use bytes::Bytes;
use chrono::Utc;
use domain::{
    ensure_reader_document_fits, DomainError, MessageSigner, StaticByteStream, MAX_READER_DOCUMENT_BYTES,
};
use futures_util::TryStreamExt;
use regex::Regex;
use serde::Deserialize;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

pub const READER_GRANT_TTL_SECONDS: i64 = 12 * 60 * 60;
const DOCUMENT_RENDER_BUDGET_BYTES: u64 = 192 * 1024 * 1024;
const DOCUMENT_RENDER_UNIT_BYTES: u64 = 1024 * 1024;
const DOCUMENT_RENDER_COPIES: u64 = 3;
const DOCUMENT_RENDER_QUEUE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct DocumentRenderGate {
    units: Arc<Semaphore>,
    total_units: u32,
    queue_timeout: Duration,
}

impl DocumentRenderGate {
    pub fn new() -> Self {
        Self::with_budget(DOCUMENT_RENDER_BUDGET_BYTES, DOCUMENT_RENDER_QUEUE_TIMEOUT)
    }

    pub fn with_budget(budget_bytes: u64, queue_timeout: Duration) -> Self {
        let total_units = u32::try_from((budget_bytes / DOCUMENT_RENDER_UNIT_BYTES).max(1)).unwrap_or(u32::MAX);
        Self {
            units: Arc::new(Semaphore::new(total_units as usize)),
            total_units,
            queue_timeout,
        }
    }

    pub async fn reserve(&self, document_bytes: u64) -> Result<OwnedSemaphorePermit, DomainError> {
        let wanted = document_bytes
            .saturating_mul(DOCUMENT_RENDER_COPIES)
            .div_ceil(DOCUMENT_RENDER_UNIT_BYTES)
            .clamp(1, u64::from(self.total_units)) as u32;
        let busy = DomainError::ServiceBusy {
            retry_after_seconds: self.queue_timeout.as_secs().max(1),
        };
        tokio::time::timeout(self.queue_timeout, self.units.clone().acquire_many_owned(wanted))
            .await
            .map_err(|_| busy)?
            .map_err(|e| DomainError::Internal(format!("Document render permits are closed: {e}")))
    }
}

pub fn body_holding_permit(content: Bytes, permit: OwnedSemaphorePermit) -> Body {
    let frames = futures_util::stream::unfold((Some(content), permit), |(content, permit)| async move {
        content.map(|bytes| (Ok::<Bytes, std::convert::Infallible>(bytes), (None, permit)))
    });
    Body::from_stream(frames)
}

impl Default for DocumentRenderGate {
    fn default() -> Self {
        Self::new()
    }
}

const CONTENT_POLICY: &str = "sandbox; default-src 'none'; img-src 'self' data:; \
style-src 'self' 'unsafe-inline'; font-src 'self' data:; media-src 'self'; \
form-action 'none'; base-uri 'none'; frame-ancestors 'self'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderTheme {
    Dark,
    Sepia,
    Light,
}

impl ReaderTheme {
    fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "dark" => Ok(Self::Dark),
            "sepia" => Ok(Self::Sepia),
            "light" => Ok(Self::Light),
            other => Err(DomainError::ValidationError(format!(
                "Unknown reader theme '{other}'"
            ))),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Sepia => "sepia",
            Self::Light => "light",
        }
    }

    fn palette(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Dark => ("#111318", "#e2e2e9", "#a8c7fa"),
            Self::Sepia => ("#f4ecd8", "#5b4636", "#8b5e3c"),
            Self::Light => ("#fcfcfc", "#1a1a1a", "#1a56db"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReaderPrefs {
    pub theme: ReaderTheme,
    pub font_px: u8,
}

impl Default for ReaderPrefs {
    fn default() -> Self {
        Self {
            theme: ReaderTheme::Dark,
            font_px: 18,
        }
    }
}

impl ReaderPrefs {
    const FONT_RANGE: std::ops::RangeInclusive<u8> = 12..=32;

    pub fn new(theme: &str, font_px: u8) -> Result<Self, DomainError> {
        if !Self::FONT_RANGE.contains(&font_px) {
            return Err(DomainError::ValidationError(format!(
                "Reader font size must be between {} and {} px",
                Self::FONT_RANGE.start(),
                Self::FONT_RANGE.end()
            )));
        }
        Ok(Self {
            theme: ReaderTheme::parse(theme)?,
            font_px,
        })
    }

    pub fn parse_segment(segment: &str) -> Result<Self, DomainError> {
        let (theme, font) = segment.split_once('.').ok_or_else(|| {
            DomainError::ValidationError(format!("Malformed reader preferences '{segment}'"))
        })?;
        let font_px = font.parse().map_err(|_| {
            DomainError::ValidationError(format!("Malformed reader font size '{font}'"))
        })?;
        Self::new(theme, font_px)
    }

    pub fn segment(self) -> String {
        format!("{}.{}", self.theme.as_str(), self.font_px)
    }
}

pub fn issue_grant(signer: &dyn MessageSigner, file_id: Uuid, now_unix: i64) -> String {
    let payload = format!(
        "{}.{}",
        file_id.simple(),
        now_unix + READER_GRANT_TTL_SECONDS
    );
    format!("{payload}.{}", signer.sign(&payload))
}

pub fn verify_grant(signer: &dyn MessageSigner, grant: &str, now_unix: i64) -> Result<Uuid, DomainError> {
    let rejected =
        || DomainError::AuthorizationError("Invalid or expired reader grant".to_string());
    let (payload, signature) = grant.rsplit_once('.').ok_or_else(rejected)?;
    if !signer.verify(payload, signature) {
        return Err(rejected());
    }
    let (file_id, expires_at) = payload.split_once('.').ok_or_else(rejected)?;
    let expires_at: i64 = expires_at.parse().map_err(|_| rejected())?;
    if expires_at <= now_unix {
        return Err(rejected());
    }
    Uuid::parse_str(file_id).map_err(|_| rejected())
}

static SCRIPT_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<script\b[^>]*>.*?</script\s*>|<script\b[^>]*/?>")
        .expect("valid script pattern")
});
static EVENT_HANDLER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("valid handler pattern")
});
static SCRIPT_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(href|src|xlink:href)\s*=\s*(["'])\s*javascript:[^"']*(["'])"#)
        .expect("valid script url pattern")
});

pub fn sanitize_chapter_html(html: &str) -> String {
    let without_scripts = SCRIPT_BLOCK.replace_all(html, "");
    let without_handlers = EVENT_HANDLER.replace_all(&without_scripts, "");
    SCRIPT_URL
        .replace_all(&without_handlers, "$1=$2#$3")
        .into_owned()
}

fn reader_stylesheet(prefs: ReaderPrefs) -> String {
    let (background, foreground, link) = prefs.theme.palette();
    format!(
        r#"<style id="foxing-reader-injected-style">
html, body {{ background: {background} !important; color: {foreground} !important; margin: 0 !important; padding: 0 !important; }}
body {{ font-size: {font}px !important; line-height: 1.75 !important; margin: 0 auto !important; padding: 2rem 1.25rem 5rem !important; max-width: 50rem !important; box-sizing: border-box !important; overflow-x: hidden !important; overflow-wrap: anywhere !important; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif !important; }}
img, svg {{ display: block !important; margin: 0 auto !important; max-width: 100% !important; max-height: calc(100vh - 4rem) !important; height: auto !important; object-fit: contain !important; }}
div, p, span, h1, h2, h3, h4, h5, h6 {{ max-width: 100% !important; }}
a {{ color: {link} !important; }}
</style>"#,
        font = prefs.font_px
    )
}

pub fn render_isolated_chapter(html: &str, prefs: ReaderPrefs) -> String {
    let sanitized = sanitize_chapter_html(html);
    let stylesheet = reader_stylesheet(prefs);
    match sanitized
        .find("</head>")
        .or_else(|| sanitized.find("<body"))
    {
        Some(index) => {
            let (before, after) = sanitized.split_at(index);
            format!("{before}{stylesheet}{after}")
        }
        None => format!("{stylesheet}{sanitized}"),
    }
}

fn is_html_mime(mime: &str) -> bool {
    mime.starts_with("application/xhtml+xml") || mime.starts_with("text/html")
}

pub fn isolation_headers(
    mime: &str,
    allow_anonymous_fetch: bool,
) -> Result<HeaderMap, DomainError> {
    let mut headers = HeaderMap::new();
    let content_type = HeaderValue::from_str(mime)
        .map_err(|e| DomainError::ExtractionError(format!("Invalid resource MIME type: {e}")))?;
    headers.insert(CONTENT_TYPE, content_type);
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_POLICY),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    if allow_anonymous_fetch {
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    }
    Ok(headers)
}

fn reader_error_message(status: StatusCode) -> String {
    match status {
        StatusCode::BAD_REQUEST => "The reader request is malformed".to_string(),
        StatusCode::UNAUTHORIZED => "Authentication required".to_string(),
        StatusCode::FORBIDDEN => "This reader link is invalid, expired or not allowed".to_string(),
        StatusCode::NOT_FOUND => "The requested book or resource does not exist".to_string(),
        StatusCode::PAYLOAD_TOO_LARGE => format!(
            "This document holds more than {} MiB of text, which is above what the reader opens",
            MAX_READER_DOCUMENT_BYTES / (1024 * 1024)
        ),
        StatusCode::UNPROCESSABLE_ENTITY => "This resource cannot be read from the book".to_string(),
        StatusCode::SERVICE_UNAVAILABLE => "The reader is busy, retry shortly".to_string(),
        status if status.is_client_error() => "The reader request was refused".to_string(),
        _ => "Internal server error".to_string(),
    }
}

pub async fn harden_error_response(response: Response) -> Response {
    let status = response.status();
    if !(status.is_client_error() || status.is_server_error()) {
        return response;
    }
    let kept: Vec<_> = [RETRY_AFTER, WWW_AUTHENTICATE, CONTENT_RANGE]
        .into_iter()
        .filter_map(|name| response.headers().get(&name).cloned().map(|value| (name, value)))
        .collect();
    let mut hardened = (status, Json(ErrorResponse::new(reader_error_message(status)))).into_response();
    let headers = hardened.headers_mut();
    headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(CONTENT_POLICY));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.extend(kept);
    hardened
}

struct ResourceRequest<'a> {
    file_id: Uuid,
    resource_path: &'a str,
    prefs: ReaderPrefs,
    allow_anonymous_fetch: bool,
    request_headers: &'a HeaderMap,
}

async fn collect_document(
    mut stream: StaticByteStream,
    declared_bytes: u64,
    resource_path: &str,
) -> Result<String, DomainError> {
    let mut document = Vec::with_capacity(declared_bytes as usize);
    while let Some(chunk) = stream
        .try_next()
        .await
        .map_err(|e| DomainError::ExtractionError(format!("Cannot read resource '{resource_path}': {e}")))?
    {
        ensure_reader_document_fits(resource_path, (document.len() + chunk.len()) as u64)?;
        document.extend_from_slice(&chunk);
    }
    String::from_utf8(document).map_err(|_| {
        DomainError::ExtractionError(format!("Resource '{resource_path}' is not valid UTF-8"))
    })
}

async fn isolated_resource(state: &AppState, request: ResourceRequest<'_>) -> Result<Response, AppError> {
    let resource = state
        .get_book_resource_use_case
        .execute(request.file_id, request.resource_path)
        .await?;
    let mut headers = isolation_headers(&resource.mime, request.allow_anonymous_fetch)?;
    let total = resource.content.size_bytes();
    if is_html_mime(&resource.mime) {
        ensure_reader_document_fits(request.resource_path, total)?;
        let render_permit = state.document_render_gate.reserve(total).await?;
        let stream = resource.content.into_stream(0, total).await?;
        let text = collect_document(stream, total, request.resource_path).await?;
        let body = Bytes::from(render_isolated_chapter(&text, request.prefs));
        drop(text);
        headers.insert(CONTENT_LENGTH, HeaderValue::from(body.len()));
        return Ok((headers, body_holding_permit(body, render_permit)).into_response());
    }
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    let range_header = request
        .request_headers
        .get(RANGE)
        .and_then(|value| value.to_str().ok());
    match parse_range(range_header, total) {
        RangeRequest::Full => {
            let stream = resource.content.into_stream(0, total).await?;
            headers.insert(CONTENT_LENGTH, HeaderValue::from(total));
            Ok((headers, Body::from_stream(stream)).into_response())
        }
        RangeRequest::Partial {
            start,
            end_inclusive,
        } => {
            let length = end_inclusive - start + 1;
            let stream = resource.content.into_stream(start, length).await?;
            headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
            headers.insert(CONTENT_RANGE, content_range(start, end_inclusive, total)?);
            Ok((StatusCode::PARTIAL_CONTENT, headers, Body::from_stream(stream)).into_response())
        }
        RangeRequest::Unsatisfiable => unsatisfiable_range(total),
    }
}

#[derive(Deserialize, Default)]
pub struct ReaderPrefsQuery {
    pub theme: Option<String>,
    pub font: Option<u8>,
}

impl ReaderPrefsQuery {
    fn resolve(&self) -> Result<ReaderPrefs, DomainError> {
        let defaults = ReaderPrefs::default();
        ReaderPrefs::new(
            self.theme.as_deref().unwrap_or(defaults.theme.as_str()),
            self.font.unwrap_or(defaults.font_px),
        )
    }
}

pub async fn redirect_to_chapter(
    State(state): State<AppState>,
    Checked(Path((file_id, page))): Checked<Path<(Uuid, usize)>>,
    Checked(Query(query)): Checked<Query<ReaderPrefsQuery>>,
) -> Result<Response, AppError> {
    let prefs = query.resolve()?;
    let chapter = state
        .read_book_chapter_use_case
        .execute(file_id, page)
        .await?;
    let chapter_path = chapter.chapter_path.ok_or_else(|| {
        DomainError::ExtractionError(format!("Chapter {page} has no archive path"))
    })?;
    let grant = issue_grant(state.reader_grant_signer.as_ref(), file_id, Utc::now().timestamp());
    let target = format!(
        "/reader-content/{grant}/{}/{}",
        prefs.segment(),
        percent_encode_path(chapter_path.trim_start_matches('/'))
    );
    Ok(Redirect::temporary(&target).into_response())
}

pub async fn serve_granted_content(
    State(state): State<AppState>,
    Checked(Path((grant, prefs, resource_path))): Checked<Path<(String, String, String)>>,
    request_headers: HeaderMap,
) -> Result<Response, AppError> {
    let file_id = verify_grant(state.reader_grant_signer.as_ref(), &grant, Utc::now().timestamp())?;
    let prefs = ReaderPrefs::parse_segment(&prefs)?;
    isolated_resource(
        &state,
        ResourceRequest {
            file_id,
            resource_path: &resource_path,
            prefs,
            allow_anonymous_fetch: true,
            request_headers: &request_headers,
        },
    )
    .await
}

pub async fn serve_authenticated_content(
    State(state): State<AppState>,
    Checked(Path((file_id, resource_path))): Checked<Path<(Uuid, String)>>,
    request_headers: HeaderMap,
) -> Result<Response, AppError> {
    isolated_resource(
        &state,
        ResourceRequest {
            file_id,
            resource_path: &resource_path,
            prefs: ReaderPrefs::default(),
            allow_anonymous_fetch: false,
            request_headers: &request_headers,
        },
    )
    .await
}
