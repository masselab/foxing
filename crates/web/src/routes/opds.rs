use crate::extract::Checked;
use crate::components::language_switch::return_target;
use crate::components::OpdsPortalPage;
use crate::error::AppError;
use crate::state::AppState;
use application::OpdsFeedType;
use axum::extract::{Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};
use leptos::prelude::*;
use serde::Deserialize;

const OPDS_MIME_TYPE: &str = "application/atom+xml;profile=opds-catalog;charset=utf-8";

const HTML_MEDIA_TYPES: [&str; 2] = ["text/html", "application/xhtml+xml"];
const FEED_MEDIA_TYPES: [&str; 3] = ["application/atom+xml", "application/xml", "text/xml"];

struct MediaPreference {
    quality_per_mille: u16,
    position: usize,
}

fn best_preference(accept: &str, media_types: &[&str]) -> Option<MediaPreference> {
    accept
        .split(',')
        .enumerate()
        .filter_map(|(position, range)| {
            let mut parts = range.split(';').map(str::trim);
            let media_type = parts.next()?.to_ascii_lowercase();
            if !media_types.contains(&media_type.as_str()) {
                return None;
            }
            let quality = parts
                .filter_map(|param| param.strip_prefix("q="))
                .find_map(|raw| raw.trim().parse::<f32>().ok())
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let quality_per_mille = (quality * 1000.0).round() as u16;
            Some(MediaPreference { quality_per_mille, position })
        })
        .filter(|preference| preference.quality_per_mille > 0)
        .max_by(|a, b| {
            a.quality_per_mille
                .cmp(&b.quality_per_mille)
                .then_with(|| b.position.cmp(&a.position))
        })
}

pub fn prefers_html_over_feed(accept: &str) -> bool {
    match (
        best_preference(accept, &HTML_MEDIA_TYPES),
        best_preference(accept, &FEED_MEDIA_TYPES),
    ) {
        (Some(_), None) => true,
        (Some(html), Some(feed)) => {
            (html.quality_per_mille, feed.position) > (feed.quality_per_mille, html.position)
        }
        (None, _) => false,
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct OpdsRootQuery {
    pub format: Option<String>,
}

pub async fn root_opds_catalog(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    Checked(Query(query)): Checked<Query<OpdsRootQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let accept = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");

    let wants_html = query.format.as_deref() != Some("xml") && prefers_html_over_feed(accept);

    if wants_html {
        return render_opds_portal(state, lang, &uri).await;
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Root, &lang.opds_feed_labels())
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

pub async fn kindle_portal(
    State(state): State<AppState>,
    uri: Uri,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    render_opds_portal(state, lang, &uri).await
}

async fn render_opds_portal(
    state: AppState,
    lang: crate::i18n::Language,
    uri: &Uri,
) -> Result<Response, AppError> {
    let books = state
        .search_books_use_case
        .execute(None, None, None)
        .await?;
    let html = view! {
        <OpdsPortalPage books=books lang=lang return_to=return_target(uri) />
    }
    .to_html();
    Ok(Html(html).into_response())
}

pub async fn all_books_opds(
    State(state): State<AppState>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::AllBooks, &lang.opds_feed_labels())
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

pub async fn recent_books_opds(
    State(state): State<AppState>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Recent, &lang.opds_feed_labels())
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

#[derive(Debug, Deserialize)]
pub struct OpdsSearchQuery {
    pub q: Option<String>,
}

pub async fn search_books_opds(
    State(state): State<AppState>,
    Checked(Query(query)): Checked<Query<OpdsSearchQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let q = query.q.unwrap_or_default();
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Search(q), &lang.opds_feed_labels())
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}
