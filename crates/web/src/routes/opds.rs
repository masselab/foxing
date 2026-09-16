use crate::components::OpdsPortalPage;
use crate::error::AppError;
use crate::routes::auth::authenticate_request;
use crate::state::AppState;
use application::OpdsFeedType;
use axum::extract::{Query, State};
use axum::http::header::{CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use domain::DomainError;
use leptos::prelude::*;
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

#[derive(Debug, Deserialize, Default)]
pub struct OpdsRootQuery {
    pub format: Option<String>,
}

pub async fn root_opds_catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OpdsRootQuery>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }

    let accept = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");

    let wants_xml = query.format.as_deref() == Some("xml")
        || accept.contains("application/atom+xml")
        || accept.contains("application/xml");

    let wants_html = !wants_xml && accept.contains("text/html");

    if wants_html {
        return render_opds_portal(state, lang).await;
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Root)
        .await?;
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(CONTENT_TYPE, OPDS_MIME_TYPE.parse().unwrap());
    Ok((StatusCode::OK, resp_headers, xml).into_response())
}

pub async fn kindle_portal(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    if let Err(DomainError::AuthenticationError(_)) = authenticate_request(&headers, &state).await {
        return Ok(unauthorized_response());
    }
    render_opds_portal(state, lang).await
}

async fn render_opds_portal(state: AppState, lang: crate::i18n::Language) -> Result<Response, AppError> {
    let books = state
        .search_books_use_case
        .execute(None, None, None)
        .await?;
    let html = view! {
        <OpdsPortalPage books=books lang=lang />
    }
    .to_html();
    Ok(Html(html).into_response())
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
