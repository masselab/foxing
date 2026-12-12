use crate::assets::{
    APPLE_TOUCH_ICON_PNG, APP_CSS, APP_CSS_VERSION, FAVICON_ICO, FAVICON_SVG, INTERFACE_FONT_WOFF2,
    THEME_INIT_JS,
};
use crate::extract::Checked;
use crate::state::AppState;
use axum::extract::{Path, RawQuery, State};
use axum::http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_TYPE, ETAG, IF_NONE_MATCH, VARY,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::fs::Metadata;
use std::time::UNIX_EPOCH;

pub async fn serve_app_css(RawQuery(query): RawQuery, headers: HeaderMap) -> Response {
    let version = APP_CSS_VERSION.as_str();
    let requested_version = query.as_deref().and_then(|query| query.strip_prefix("v="));
    if requested_version == Some(version) {
        return (
            [
                (CONTENT_TYPE, "text/css; charset=utf-8"),
                (CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            APP_CSS,
        )
            .into_response();
    }
    let tag = format!("\"{version}\"");
    if matches_entity_tag(&headers, &tag) {
        return (
            StatusCode::NOT_MODIFIED,
            [(ETAG, tag), (CACHE_CONTROL, "no-cache".to_string())],
        )
            .into_response();
    }
    (
        [
            (CONTENT_TYPE, "text/css; charset=utf-8".to_string()),
            (CACHE_CONTROL, "no-cache".to_string()),
            (ETAG, tag),
        ],
        APP_CSS,
    )
        .into_response()
}

pub async fn serve_theme_init() -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (CACHE_CONTROL, "public, max-age=3600"),
        ],
        THEME_INIT_JS,
    )
}

pub async fn serve_interface_font() -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "font/woff2"),
            (CACHE_CONTROL, "public, max-age=604800"),
        ],
        INTERFACE_FONT_WOFF2,
    )
}

const ICON_CACHE_CONTROL: &str = "public, max-age=86400";

pub async fn serve_favicon_svg() -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "image/svg+xml"),
            (CACHE_CONTROL, ICON_CACHE_CONTROL),
        ],
        FAVICON_SVG,
    )
}

pub async fn serve_favicon_ico() -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "image/x-icon"),
            (CACHE_CONTROL, ICON_CACHE_CONTROL),
        ],
        FAVICON_ICO,
    )
}

pub async fn serve_apple_touch_icon() -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "image/png"),
            (CACHE_CONTROL, ICON_CACHE_CONTROL),
        ],
        APPLE_TOUCH_ICON_PNG,
    )
}

fn islands_content_type(file_name: &str) -> Option<&'static str> {
    match file_name.rsplit_once('.')?.1 {
        "js" => Some("text/javascript; charset=utf-8"),
        "wasm" => Some("application/wasm"),
        _ => None,
    }
}

fn is_plain_file_name(file_name: &str) -> bool {
    !file_name.is_empty()
        && !file_name.starts_with('.')
        && file_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get(ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|part| part.trim().starts_with("gzip")))
}

fn entity_tag(metadata: &Metadata, gzip: bool) -> Option<String> {
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let suffix = if gzip { "-gz" } else { "" };
    Some(format!("\"{:x}-{:x}{suffix}\"", metadata.len(), modified))
}

fn matches_entity_tag(headers: &HeaderMap, tag: &str) -> bool {
    headers
        .get(IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(',').any(|candidate| candidate.trim() == tag))
}

pub async fn serve_islands_asset(
    State(state): State<AppState>,
    Checked(Path(file_name)): Checked<Path<String>>,
    headers: HeaderMap,
) -> Response {
    let Some(content_type) =
        islands_content_type(&file_name).filter(|_| is_plain_file_name(&file_name))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let plain_path = state.islands_dir.join(&file_name);
    let gzip_path = state.islands_dir.join(format!("{file_name}.gz"));
    let (path, gzip) = match tokio::fs::metadata(&gzip_path).await {
        Ok(_) if accepts_gzip(&headers) => (gzip_path, true),
        _ => (plain_path, false),
    };
    let Ok(metadata) = tokio::fs::metadata(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(tag) = entity_tag(&metadata, gzip) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(tag_value) = HeaderValue::from_str(&tag) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = if matches_entity_tag(&headers, &tag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        match tokio::fs::read(&path).await {
            Ok(bytes) => ([(CONTENT_TYPE, content_type)], bytes).into_response(),
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    let response_headers = response.headers_mut();
    response_headers.insert(ETAG, tag_value);
    response_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response_headers.insert(VARY, HeaderValue::from_static("Accept-Encoding"));
    if gzip {
        response_headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
    }
    response
}
