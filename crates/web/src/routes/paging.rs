use axum::http::Uri;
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
    let name = pair.split('=').next().unwrap_or_default();
    matches!(name, "after" | "before")
}

pub fn unanchored_location(uri: &Uri) -> String {
    let kept: Vec<&str> = uri
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty() && !is_anchor_param(pair))
        .collect();
    if kept.is_empty() {
        uri.path().to_string()
    } else {
        format!("{}?{}", uri.path(), kept.join("&"))
    }
}

pub fn stale_anchor_redirect(error: &DomainError, page: PageRequest, uri: &Uri) -> Option<Response> {
    let anchored = page.anchor().is_some();
    (anchored && matches!(error, DomainError::NotFound(_)))
        .then(|| Redirect::to(&unanchored_location(uri)).into_response())
}
