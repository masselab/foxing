use crate::error::AppError;
use crate::routes::auth::authenticate_request;
use crate::state::AppState;
use application::OpdsFeedType;
use axum::extract::{Query, State};
use axum::http::header::{CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use domain::DomainError;
use serde::Deserialize;

const OPDS_MIME_TYPE: &str = "application/atom+xml;profile=opds-catalog;charset=utf-8";

fn unauthorized_response() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        WWW_AUTHENTICATE,
        "Basic realm=\"Calibre Library\", charset=\"UTF-8\"".parse().unwrap(),
    );
    (StatusCode::UNAUTHORIZED, headers, "Authentication required\n").into_response()
}

pub async fn root_opds_catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Root)
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

pub async fn all_books_opds(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::AllBooks)
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

pub async fn recent_books_opds(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Recent)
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
    headers: HeaderMap,
    Query(query): Query<OpdsSearchQuery>,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }

    let q = query.q.unwrap_or_default();
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Search(q))
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}
