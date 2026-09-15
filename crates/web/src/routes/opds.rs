use crate::error::AppError;
use crate::state::AppState;
use application::OpdsFeedType;
use axum::extract::{Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use serde::Deserialize;

const OPDS_MIME_TYPE: &str = "application/atom+xml;profile=opds-catalog;charset=utf-8";

pub async fn root_opds_catalog(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Root)
        .await?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((headers, xml))
}

pub async fn all_books_opds(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::AllBooks)
        .await?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((headers, xml))
}

pub async fn recent_books_opds(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Recent)
        .await?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((headers, xml))
}

#[derive(Debug, Deserialize)]
pub struct OpdsSearchQuery {
    pub q: Option<String>,
}

pub async fn search_books_opds(
    State(state): State<AppState>,
    Query(query): Query<OpdsSearchQuery>,
) -> Result<impl IntoResponse, AppError> {
    let q = query.q.unwrap_or_default();
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Search(q))
        .await?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((headers, xml))
}
