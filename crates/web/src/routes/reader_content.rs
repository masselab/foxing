use crate::error::{AppError, ErrorResponse};
use crate::extract::Checked;
use crate::reader_limits::{deadline_body, detached_chunks, ReaderClient};
use crate::reader_positions::{ReaderNavigation, ReaderView};
use crate::routes::file_response::{content_range, parse_range, unsatisfiable_range, RangeRequest};
use crate::security::percent_encode_path;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_ORIGIN, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, RANGE, REFERRER_POLICY, RETRY_AFTER, WWW_AUTHENTICATE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Extension;
use axum::Json;
use bytes::Bytes;
use chrono::Utc;
use domain::{
    ensure_reader_document_fits, remove_xml_forbidden_characters, DomainError, MessageSigner,
    StaticByteStream, MAX_READER_DOCUMENT_BYTES,
};
use futures_util::TryStreamExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::LazyLock;
use uuid::Uuid;

pub const READER_GRANT_TTL_SECONDS: i64 = 12 * 60 * 60;

pub(crate) const CONTENT_POLICY: &str =
    "sandbox allow-same-origin; default-src 'none'; img-src 'self' data:; \
style-src 'self' 'unsafe-inline'; font-src 'self' data:; media-src 'self'; \
form-action 'none'; base-uri 'none'; frame-ancestors 'self'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderTheme {
    Dark,
    Sepia,
    Light,
}

impl ReaderTheme {
    pub(crate) fn parse(raw: &str) -> Result<Self, DomainError> {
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

    pub(crate) fn palette(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Dark => ("#111318", "#e2e2e9", "#a8c7fa"),
            Self::Sepia => ("#f4ecd8", "#5b4636", "#8b5e3c"),
            Self::Light => ("#fcfcfc", "#1a1a1a", "#1a56db"),
        }
    }

    fn color_scheme(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Sepia | Self::Light => "light",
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

const ANONYMOUS_HOLDER: &str = "anonymous";

fn holder_segment(holder: &ReaderClient) -> String {
    match holder {
        ReaderClient::Account(user_id) => user_id.simple().to_string(),
        ReaderClient::Anonymous => ANONYMOUS_HOLDER.to_string(),
    }
}

fn parse_holder(segment: &str) -> Option<ReaderClient> {
    if segment == ANONYMOUS_HOLDER {
        return Some(ReaderClient::Anonymous);
    }
    Uuid::try_parse(segment).ok().map(ReaderClient::Account)
}

pub fn issue_grant(
    signer: &dyn MessageSigner,
    file_id: Uuid,
    holder: &ReaderClient,
    view_id: Uuid,
    turn: u64,
    now_unix: i64,
) -> String {
    let payload = format!(
        "{}.{}.{}.{}.{turn}",
        file_id.simple(),
        holder_segment(holder),
        now_unix + READER_GRANT_TTL_SECONDS,
        view_id.simple()
    );
    format!("{payload}.{}", signer.sign(&payload))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderGrant {
    pub file_id: Uuid,
    pub holder: ReaderClient,
    pub expires_at: i64,
    pub view_id: Uuid,
    pub turn: u64,
}

impl ReaderGrant {
    fn navigation(&self) -> ReaderNavigation {
        ReaderNavigation {
            view: ReaderView {
                holder: self.holder.clone(),
                file_id: self.file_id,
                view_id: self.view_id,
            },
            turn: self.turn,
        }
    }
}

pub fn verify_grant(
    signer: &dyn MessageSigner,
    grant: &str,
    now_unix: i64,
) -> Result<ReaderGrant, DomainError> {
    let rejected =
        || DomainError::AuthorizationError("Invalid or expired reader grant".to_string());
    let (payload, signature) = grant.rsplit_once('.').ok_or_else(rejected)?;
    if !signer.verify(payload, signature) {
        return Err(rejected());
    }
    let mut fields = payload.split('.');
    let (Some(file_id), Some(holder), Some(expires_at), Some(view_id), Some(turn), None) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return Err(rejected());
    };
    let expires_at: i64 = expires_at.parse().map_err(|_| rejected())?;
    if expires_at <= now_unix {
        return Err(rejected());
    }
    Ok(ReaderGrant {
        file_id: Uuid::parse_str(file_id).map_err(|_| rejected())?,
        holder: parse_holder(holder).ok_or_else(rejected)?,
        expires_at,
        view_id: Uuid::try_parse(view_id).map_err(|_| rejected())?,
        turn: turn.parse().map_err(|_| rejected())?,
    })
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

fn without_matches(text: String, pattern: &Regex, replacement: &str) -> String {
    let changed = match pattern.replace_all(&text, replacement) {
        Cow::Owned(changed) => Some(changed),
        Cow::Borrowed(_) => None,
    };
    changed.unwrap_or(text)
}

fn sanitized_chapter(html: String) -> String {
    let without_scripts = without_matches(html, &SCRIPT_BLOCK, "");
    let without_handlers = without_matches(without_scripts, &EVENT_HANDLER, "");
    without_matches(without_handlers, &SCRIPT_URL, "$1=$2#$3")
}

pub fn sanitize_chapter_html(html: &str) -> String {
    sanitized_chapter(html.to_string())
}

fn reader_stylesheet(prefs: ReaderPrefs) -> String {
    let (background, foreground, link) = prefs.theme.palette();
    format!(
        r#"<style id="foxing-reader-injected-style">
:root {{ color-scheme: {scheme} !important; }}
html, body {{ background: {background} !important; color: {foreground} !important; margin: 0 !important; padding: 0 !important; }}
body * {{ color: inherit !important; -webkit-text-fill-color: currentColor !important; background-color: transparent !important; }}
body {{ font-size: {font}px !important; line-height: 1.75 !important; margin: 0 auto !important; padding: 2rem 1.25rem 5rem !important; max-width: 50rem !important; box-sizing: border-box !important; overflow-x: hidden !important; overflow-wrap: anywhere !important; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif !important; }}
img, svg {{ display: block !important; margin: 0 auto !important; max-width: 100% !important; max-height: calc(100vh - 4rem) !important; height: auto !important; object-fit: contain !important; }}
div, p, span, h1, h2, h3, h4, h5, h6 {{ max-width: 100% !important; }}
body a, body a * {{ color: {link} !important; }}
</style>"#,
        font = prefs.font_px,
        scheme = prefs.theme.color_scheme()
    )
}

pub fn render_isolated_chapter(html: String, prefs: ReaderPrefs) -> String {
    let mut sanitized = sanitized_chapter(html);
    let stylesheet = reader_stylesheet(prefs);
    let index = sanitized
        .find("</head>")
        .or_else(|| sanitized.find("<body"))
        .unwrap_or(0);
    sanitized.insert_str(index, &stylesheet);
    sanitized
}

fn is_html_mime(mime: &str) -> bool {
    mime.starts_with("application/xhtml+xml") || mime.starts_with("text/html")
}

fn is_playable_media_mime(mime: &str) -> bool {
    mime.starts_with("audio/") || mime.starts_with("video/")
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
        StatusCode::UNPROCESSABLE_ENTITY => {
            "This resource cannot be read from the book".to_string()
        }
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
        .filter_map(|name| {
            response
                .headers()
                .get(&name)
                .cloned()
                .map(|value| (name, value))
        })
        .collect();
    let mut hardened = (
        status,
        Json(ErrorResponse::new(reader_error_message(status))),
    )
        .into_response();
    let headers = hardened.headers_mut();
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_POLICY),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.extend(kept);
    hardened
}

struct ResourceRequest<'a> {
    client: &'a ReaderClient,
    file_id: Uuid,
    resource_path: &'a str,
    prefs: ReaderPrefs,
    allow_anonymous_fetch: bool,
    request_headers: &'a HeaderMap,
    navigation: Option<ReaderNavigation>,
}

async fn collect_document(
    mut stream: StaticByteStream,
    declared_bytes: u64,
    resource_path: &str,
) -> Result<String, DomainError> {
    let mut document = Vec::with_capacity(declared_bytes as usize);
    while let Some(chunk) = stream.try_next().await.map_err(|e| {
        DomainError::ExtractionError(format!("Cannot read resource '{resource_path}': {e}"))
    })? {
        ensure_reader_document_fits(resource_path, (document.len() + chunk.len()) as u64)?;
        document.extend_from_slice(&chunk);
    }
    let mut text = String::from_utf8(document).map_err(|_| {
        DomainError::ExtractionError(format!("Resource '{resource_path}' is not valid UTF-8"))
    })?;
    remove_xml_forbidden_characters(&mut text);
    Ok(text)
}

async fn isolated_resource(
    state: &AppState,
    request: ResourceRequest<'_>,
) -> Result<Response, AppError> {
    let resource = state
        .get_book_resource_use_case
        .execute(request.file_id, request.resource_path)
        .await?;
    let mut headers = isolation_headers(&resource.mime, request.allow_anonymous_fetch)?;
    let total = resource.content.size_bytes();
    if is_html_mime(&resource.mime) {
        if let (Some(navigation), Some(page)) = (request.navigation, resource.spine_index) {
            state.reader_positions.record(navigation, page);
        }
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        ensure_reader_document_fits(request.resource_path, total)?;
        let mut reservation = state
            .reader_gates
            .documents
            .reserve(request.client, total)
            .await?;
        let stream = resource.content.into_stream(0, total).await?;
        let text = collect_document(stream, total, request.resource_path).await?;
        let body = Bytes::from(render_isolated_chapter(text, request.prefs));
        reservation.shrink_to(body.len() as u64);
        headers.insert(CONTENT_LENGTH, HeaderValue::from(body.len()));
        let body = deadline_body(
            detached_chunks(body),
            reservation,
            state.reader_gates.send_pace,
        );
        return Ok((headers, body).into_response());
    }
    headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    let range_header = request
        .request_headers
        .get(RANGE)
        .and_then(|value| value.to_str().ok());
    let (status, start, length) = match parse_range(range_header, total) {
        RangeRequest::Full => (StatusCode::OK, 0, total),
        RangeRequest::Partial {
            start,
            end_inclusive,
        } => {
            headers.insert(CONTENT_RANGE, content_range(start, end_inclusive, total)?);
            (
                StatusCode::PARTIAL_CONTENT,
                start,
                end_inclusive - start + 1,
            )
        }
        RangeRequest::Unsatisfiable => return unsatisfiable_range(total),
    };
    let pace = if is_playable_media_mime(&resource.mime) {
        state.reader_gates.media_send_pace
    } else {
        state.reader_gates.send_pace
    };
    let share = state.reader_gates.streams.admit(request.client).await?;
    let stream = resource.content.into_stream(start, length).await?;
    headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    let body = deadline_body(stream, share, pace);
    Ok((status, headers, body).into_response())
}

#[derive(Deserialize, Default)]
pub struct ReaderPrefsQuery {
    pub theme: Option<String>,
    pub font: Option<u8>,
    pub view: Option<Uuid>,
    pub turn: Option<u64>,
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
    Extension(client): Extension<ReaderClient>,
    Checked(Path((file_id, page))): Checked<Path<(Uuid, usize)>>,
    Checked(Query(query)): Checked<Query<ReaderPrefsQuery>>,
) -> Result<Response, AppError> {
    let prefs = query.resolve()?;
    let chapter_path = state
        .read_book_chapter_use_case
        .locate(file_id, page)
        .await?
        .location
        .chapter_path;
    let view_id = query.view.unwrap_or_else(Uuid::new_v4);
    let turn = query.turn.unwrap_or_default();
    state.reader_positions.record(
        ReaderNavigation {
            view: ReaderView {
                holder: client.clone(),
                file_id,
                view_id,
            },
            turn,
        },
        page,
    );
    let grant = issue_grant(
        state.reader_grant_signer.as_ref(),
        file_id,
        &client,
        view_id,
        turn,
        Utc::now().timestamp(),
    );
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
    let grant = verify_grant(
        state.reader_grant_signer.as_ref(),
        &grant,
        Utc::now().timestamp(),
    )?;
    let prefs = ReaderPrefs::parse_segment(&prefs)?;
    isolated_resource(
        &state,
        ResourceRequest {
            client: &grant.holder,
            file_id: grant.file_id,
            resource_path: &resource_path,
            prefs,
            allow_anonymous_fetch: true,
            request_headers: &request_headers,
            navigation: Some(grant.navigation()),
        },
    )
    .await
}

pub async fn serve_authenticated_content(
    State(state): State<AppState>,
    Extension(client): Extension<ReaderClient>,
    Checked(Path((file_id, resource_path))): Checked<Path<(Uuid, String)>>,
    request_headers: HeaderMap,
) -> Result<Response, AppError> {
    isolated_resource(
        &state,
        ResourceRequest {
            client: &client,
            file_id,
            resource_path: &resource_path,
            prefs: ReaderPrefs::default(),
            allow_anonymous_fetch: false,
            request_headers: &request_headers,
            navigation: None,
        },
    )
    .await
}

#[derive(Serialize)]
pub struct ReaderPosition {
    pub page: usize,
}

pub async fn current_reader_position(
    State(state): State<AppState>,
    Extension(client): Extension<ReaderClient>,
    Checked(Path((file_id, view_id))): Checked<Path<(Uuid, Uuid)>>,
) -> Result<Response, AppError> {
    let view = ReaderView {
        holder: client,
        file_id,
        view_id,
    };
    let page = state.reader_positions.current(&view).ok_or_else(|| {
        DomainError::NotFound("This reader has not opened a chapter yet".to_string())
    })?;
    Ok(([(CACHE_CONTROL, "no-store")], Json(ReaderPosition { page })).into_response())
}
