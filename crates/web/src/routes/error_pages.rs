use crate::components::language_switch::return_target;
use crate::components::{ErrorPage, PageProblem};
use crate::error::ErrorResponse;
use crate::i18n::Language;
use crate::security::prefers_html;
use axum::extract::Request;
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use leptos::prelude::*;

const API_PREFIX: &str = "/api/";

fn render_error_page(
    lang: Language,
    status: StatusCode,
    problem: PageProblem,
    uri: &Uri,
) -> Response {
    let return_to = return_target(uri);
    let html = view! { <ErrorPage lang=lang status=status problem=problem return_to=return_to /> }
        .to_html();
    (status, Html(html)).into_response()
}

fn is_html(response: &Response) -> bool {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|content_type| content_type.starts_with("text/html"))
}

fn is_api_path(path: &str) -> bool {
    path == API_PREFIX.trim_end_matches('/') || path.starts_with(API_PREFIX)
}

pub async fn html_error_pages(lang: Language, uri: Uri, request: Request, next: Next) -> Response {
    let browser_navigation =
        matches!(*request.method(), Method::GET | Method::HEAD) && prefers_html(request.headers());
    let response = next.run(request).await;
    if !browser_navigation || is_html(&response) {
        return response;
    }
    let status = response.status();
    let Some(problem) = PageProblem::from_error_status(status) else {
        return response;
    };
    let mut page = render_error_page(lang, status, problem, &uri);
    if let Some(retry_after) = response.headers().get(RETRY_AFTER) {
        page.headers_mut().insert(RETRY_AFTER, retry_after.clone());
    }
    page
}

pub async fn unknown_route(lang: Language, uri: Uri, headers: HeaderMap) -> Response {
    if prefers_html(&headers) && !is_api_path(uri.path()) {
        return render_error_page(lang, StatusCode::NOT_FOUND, PageProblem::NotFound, &uri);
    }
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse::new("No route matches this address")),
    )
        .into_response()
}
