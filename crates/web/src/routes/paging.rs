use crate::components::form_notice::CatalogNotice;
use axum::http::header::REFERER;
use axum::http::{HeaderMap, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use domain::{DomainError, PageAnchor, PageRequest};
use uuid::Uuid;

pub fn page_request(
    page: Option<u32>,
    per_page: u32,
    after: Option<Uuid>,
    before: Option<Uuid>,
) -> Result<PageRequest, DomainError> {
    let page = page.unwrap_or(1);
    match (after, before) {
        (None, None) => PageRequest::new(page, per_page),
        (Some(id), None) => PageRequest::anchored(page, per_page, PageAnchor::After(id)),
        (None, Some(id)) => PageRequest::anchored(page, per_page, PageAnchor::Before(id)),
        (Some(_), Some(_)) => Err(DomainError::ValidationError(
            "A page starts either after or before a book, not both".to_string(),
        )),
    }
}

fn is_anchor_param(pair: &str) -> bool {
    matches!(param_name(pair), "after" | "before")
}

pub fn unanchored_location(uri: &Uri) -> String {
    located_query(uri, |pair| {
        (!is_anchor_param(pair)).then(|| pair.to_string())
    })
}

fn located_query(uri: &Uri, kept: impl Fn(&str) -> Option<String>) -> String {
    let kept: Vec<String> = uri
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(kept)
        .collect();
    if kept.is_empty() {
        uri.path().to_string()
    } else {
        format!("{}?{}", uri.path(), kept.join("&"))
    }
}

fn param_name(pair: &str) -> &str {
    pair.split('=').next().unwrap_or_default()
}

pub fn relocated_page_location(uri: &Uri, page: u32) -> String {
    if page == 1 {
        return located_query(uri, |pair| {
            (param_name(pair) != "page" && !is_anchor_param(pair)).then(|| pair.to_string())
        });
    }
    located_query(uri, |pair| match param_name(pair) {
        "page" => Some(format!("page={page}")),
        _ => Some(pair.to_string()),
    })
}

fn is_notice_param(pair: &str) -> bool {
    matches!(
        param_name(pair),
        "status" | "uploaded" | "upload_error" | "to_check"
    )
}

pub fn catalog_location_with_notice(headers: &HeaderMap, notice: CatalogNotice) -> String {
    let origin_view = headers
        .get(REFERER)
        .and_then(|referer| Uri::try_from(referer.as_bytes()).ok())
        .filter(|uri| uri.path() == "/")
        .unwrap_or_else(|| Uri::from_static("/"));
    let view = located_query(&origin_view, |pair| {
        (!is_anchor_param(pair) && !is_notice_param(pair)).then(|| pair.to_string())
    });
    let separator = if view.contains('?') { '&' } else { '?' };
    format!("{view}{separator}status={}", notice.code())
}

pub fn stale_anchor_redirect(
    error: &DomainError,
    page: PageRequest,
    uri: &Uri,
) -> Option<Response> {
    page.anchor()?;
    match error {
        DomainError::NotFound(_) => Some(Redirect::to(&unanchored_location(uri)).into_response()),
        DomainError::MisplacedPageAnchor { page } => {
            Some(Redirect::to(&relocated_page_location(uri, *page)).into_response())
        }
        _ => None,
    }
}
