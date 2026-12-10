use crate::i18n::Language;
use crate::routes::reader_content::{ReaderTheme, CONTENT_POLICY};
use crate::security::prefers_html;
use axum::extract::Request;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, REFERRER_POLICY, RETRY_AFTER, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use leptos::prelude::*;

const FETCH_DESTINATION: &str = "sec-fetch-dest";
const READER_CONTENT_PREFIX: &str = "/reader-content/";

fn is_frame_navigation(method: &Method, headers: &HeaderMap) -> bool {
    let destination = headers
        .get(FETCH_DESTINATION)
        .and_then(|value| value.to_str().ok());
    let navigates = match destination {
        Some(destination) => matches!(destination, "iframe" | "frame" | "document"),
        None => prefers_html(headers),
    };
    [Method::GET, Method::HEAD].contains(method) && navigates
}

fn requested_theme(uri: &Uri) -> ReaderTheme {
    let from_query = uri.query().and_then(|query| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("theme="))
    });
    let from_path = uri
        .path()
        .strip_prefix(READER_CONTENT_PREFIX)
        .and_then(|rest| rest.split('/').nth(1))
        .and_then(|prefs| prefs.split_once('.'))
        .map(|(theme, _)| theme);
    from_query
        .or(from_path)
        .and_then(|theme| ReaderTheme::parse(theme).ok())
        .unwrap_or(ReaderTheme::Dark)
}

#[component]
fn ReaderFrameError(lang: Language, theme: ReaderTheme, status: StatusCode) -> impl IntoView {
    let (background, text, _) = theme.palette();
    let style = format!(
        "html,body{{margin:0;min-height:100%;}}\
body{{display:flex;align-items:center;justify-content:center;box-sizing:border-box;min-height:100vh;\
padding:1.5rem;background:{background};color:{text};font:1rem/1.6 system-ui,-apple-system,'Segoe UI',sans-serif;}}\
main{{max-width:32rem;text-align:center;overflow-wrap:anywhere;}}\
h1{{font-size:1.25rem;line-height:1.4;margin:0 0 .5rem;}}p{{margin:0;}}"
    );
    let message = lang.reader_frame_error(status);
    view! {
        <html lang=lang.as_str()>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <title>{message}</title>
                <style>{style}</style>
            </head>
            <body>
                <main role="alert">
                    <h1>{message}</h1>
                    <p>{lang.reader_frame_hint()}</p>
                </main>
            </body>
        </html>
    }
}

fn frame_error_page(
    lang: Language,
    theme: ReaderTheme,
    status: StatusCode,
    failed: &Response,
) -> Response {
    let html = format!(
        "<!DOCTYPE html>{}",
        view! { <ReaderFrameError lang=lang theme=theme status=status /> }.to_html()
    );
    let mut page = (status, Html(html)).into_response();
    let headers = page.headers_mut();
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_POLICY),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(retry_after) = failed.headers().get(RETRY_AFTER) {
        headers.insert(RETRY_AFTER, retry_after.clone());
    }
    page
}

pub async fn frame_error_pages(lang: Language, uri: Uri, request: Request, next: Next) -> Response {
    let navigation = is_frame_navigation(request.method(), request.headers());
    let response = next.run(request).await;
    let status = response.status();
    if !navigation || !(status.is_client_error() || status.is_server_error()) {
        return response;
    }
    frame_error_page(lang, requested_theme(&uri), status, &response)
}
