use crate::assets::{
    APP_CSS_PATH, FAVICON_PATH, INTERFACE_FONT_PATH, ISLANDS_ROUTE, THEME_INIT_PATH,
};
use crate::error::AppError;
use crate::reader_limits::ReaderClient;
use crate::security::{
    basic_credentials_from, percent_encode_path, prefers_html, session_token_from, CurrentUser,
};
use crate::state::AppState;
use axum::extract::{MatchedPath, Request, State};
use axum::http::header::{HOST, ORIGIN, REFERER, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum::Json;
use domain::{DomainError, User, UserRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessPolicy {
    Public,
    Reader,
    Member,
    Admin,
}

#[derive(Clone, Copy, Debug)]
pub struct RoutePolicy {
    pub method: &'static str,
    pub path: &'static str,
    pub policy: AccessPolicy,
}

const fn rule(method: &'static str, path: &'static str, policy: AccessPolicy) -> RoutePolicy {
    RoutePolicy {
        method,
        path,
        policy,
    }
}

use AccessPolicy::{Admin, Member, Public, Reader};

pub const ROUTE_POLICIES: &[RoutePolicy] = &[
    rule("GET", "/healthz", Public),
    rule("GET", APP_CSS_PATH, Public),
    rule("GET", THEME_INIT_PATH, Public),
    rule("GET", FAVICON_PATH, Public),
    rule("GET", INTERFACE_FONT_PATH, Public),
    rule("GET", ISLANDS_ROUTE, Public),
    rule("GET", "/set-language", Public),
    rule("GET", "/login", Public),
    rule("POST", "/login", Public),
    rule("POST", "/api/auth/login", Public),
    rule("POST", "/api/auth/logout", Public),
    rule("GET", "/api/auth/me", Public),
    rule("GET", "/reader-content/:grant/:prefs/*path", Public),
    rule("GET", "/", Reader),
    rule("GET", "/fragments/books", Reader),
    rule("GET", "/reader/:file_id", Reader),
    rule("GET", "/opds", Reader),
    rule("GET", "/opds/portal", Reader),
    rule("GET", "/kindle", Reader),
    rule("GET", "/opds/books", Reader),
    rule("GET", "/opds/recent", Reader),
    rule("GET", "/opds/search", Reader),
    rule("GET", "/api/books", Reader),
    rule("GET", "/api/books/:file_id/download", Reader),
    rule("GET", "/api/books/:file_id/stream", Reader),
    rule("GET", "/opds/covers/:book_id", Reader),
    rule("GET", "/opds/books/:file_id/download", Reader),
    rule("GET", "/api/books/:file_id/pdf-page/:page", Reader),
    rule("GET", "/api/books/:file_id/chapter/:page", Reader),
    rule("GET", "/api/books/:file_id/chapter-html/:page", Reader),
    rule(
        "GET",
        "/api/books/:file_id/reader-position/:view_id",
        Reader,
    ),
    rule("GET", "/api/books/:file_id/content/*path", Reader),
    rule("GET", "/api/covers/:book_id", Reader),
    rule("PATCH", "/api/books/:id", Member),
    rule("POST", "/api/books/upload", Member),
    rule("POST", "/api/books/:file_id/compress", Member),
    rule("POST", "/api/books/:file_id/send-to-device", Member),
    rule("GET", "/api/devices", Member),
    rule("GET", "/account", Member),
    rule("POST", "/account/password", Member),
    rule("POST", "/account/app-passwords", Member),
    rule("POST", "/account/app-passwords/:id/delete", Member),
    rule("DELETE", "/api/books/:id", Admin),
    rule("POST", "/api/books/:id/delete", Admin),
    rule("GET", "/settings", Admin),
    rule("GET", "/settings/devices", Admin),
    rule("POST", "/settings/devices", Admin),
    rule("GET", "/settings/smtp", Admin),
    rule("POST", "/settings/smtp", Admin),
    rule("GET", "/settings/plugins", Admin),
    rule("GET", "/settings/import", Admin),
    rule("GET", "/settings/users", Admin),
    rule("POST", "/settings/users", Admin),
    rule("POST", "/settings/users/:id/role", Admin),
    rule("POST", "/settings/users/:id/password", Admin),
    rule("POST", "/settings/users/:id/delete", Admin),
    rule("POST", "/api/import/calibre/path", Admin),
    rule("POST", "/api/import/calibre/upload", Admin),
    rule("GET", "/api/settings/smtp", Admin),
    rule("POST", "/api/settings/smtp/test", Admin),
    rule("POST", "/api/auth/register", Admin),
    rule("POST", "/api/devices", Admin),
    rule("GET", "/api/devices/form", Admin),
    rule("POST", "/api/devices/form", Admin),
    rule("DELETE", "/api/devices/:id", Admin),
    rule("POST", "/api/devices/:id/delete", Admin),
    rule("GET", "/api/plugins", Admin),
    rule("POST", "/api/plugins/upload", Admin),
    rule("POST", "/api/plugins/:id/delete", Admin),
    rule("DELETE", "/api/plugins/:id", Admin),
    rule("GET", "/api/plugins/:id/config", Admin),
    rule("PUT", "/api/plugins/:id/config", Admin),
    rule("POST", "/api/plugins/:id/config", Admin),
];

pub fn policy_for(method: &Method, matched_path: &str) -> AccessPolicy {
    let method = if method == Method::HEAD {
        "GET"
    } else {
        method.as_str()
    };
    ROUTE_POLICIES
        .iter()
        .find(|route| route.method == method && route.path == matched_path)
        .map(|route| route.policy)
        .unwrap_or(Admin)
}

enum Denial {
    Unauthenticated,
    Forbidden(&'static str),
}

pub async fn access_guard(
    State(state): State<AppState>,
    matched_path: MatchedPath,
    mut request: Request,
    next: Next,
) -> Response {
    let policy = policy_for(request.method(), matched_path.as_str());

    if is_cross_origin_write(request.method(), request.headers()) {
        return deny(
            &request,
            Denial::Forbidden("Cross-origin request rejected"),
            CredentialSources::SessionOnly,
        );
    }

    let credentials = credential_sources(policy, request.method());
    let (user, reader_client) = match resolve_caller(&state, request.headers(), credentials).await {
        Ok(Some((user, reader_client))) => (Some(user), reader_client),
        Ok(None) => (None, ReaderClient::Anonymous),
        Err(DomainError::AuthenticationError(_)) => {
            return deny(&request, Denial::Unauthenticated, credentials);
        }
        Err(other) => return AppError(other).into_response(),
    };

    if let Err(denial) = evaluate(policy, user.as_ref()) {
        return deny(&request, denial, credentials);
    }

    request.extensions_mut().insert(CurrentUser(user));
    request.extensions_mut().insert(reader_client);
    next.run(request).await
}

fn evaluate(policy: AccessPolicy, user: Option<&User>) -> Result<(), Denial> {
    match (policy, user) {
        (Public, _) => Ok(()),
        (Reader, Some(_)) | (Member, Some(_)) => Ok(()),
        (Reader, None) | (Member, None) | (Admin, None) => Err(Denial::Unauthenticated),
        (Admin, Some(user)) if user.role == UserRole::Admin => Ok(()),
        (Admin, Some(_)) => Err(Denial::Forbidden("Administrator role required")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialSources {
    SessionOnly,
    SessionOrBasic,
}

pub fn credential_sources(policy: AccessPolicy, method: &Method) -> CredentialSources {
    let reads = method == Method::GET || method == Method::HEAD;
    if policy == Reader && reads {
        CredentialSources::SessionOrBasic
    } else {
        CredentialSources::SessionOnly
    }
}

async fn resolve_caller(
    state: &AppState,
    headers: &HeaderMap,
    sources: CredentialSources,
) -> Result<Option<(User, ReaderClient)>, DomainError> {
    if let Some(token) = session_token_from(headers) {
        if let Some(resolved) = state.resolve_session_use_case.execute(&token).await? {
            let reader_client = ReaderClient::Account(resolved.user.id);
            return Ok(Some((resolved.user, reader_client)));
        }
    }
    if sources == CredentialSources::SessionOnly {
        return Ok(None);
    }
    match basic_credentials_from(headers) {
        Some(credentials) => {
            if let Some(user) = state
                .manage_app_passwords_use_case
                .authenticate(&credentials.username, &credentials.password)
                .await?
            {
                let reader_client = ReaderClient::Account(user.id);
                return Ok(Some((user, reader_client)));
            }
            let user = state
                .authenticate_user_use_case
                .execute(&credentials.username, &credentials.password)
                .await?;
            let reader_client = ReaderClient::Account(user.id);
            Ok(Some((user, reader_client)))
        }
        None => Ok(None),
    }
}

fn is_cross_origin_write(method: &Method, headers: &HeaderMap) -> bool {
    if [Method::GET, Method::HEAD, Method::OPTIONS].contains(method) {
        return false;
    }
    let fetch_site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    if fetch_site == Some("cross-site") {
        return true;
    }
    let source = headers
        .get(ORIGIN)
        .or_else(|| headers.get(REFERER))
        .and_then(|value| value.to_str().ok());
    let Some(source) = source else {
        return false;
    };
    let host = headers.get(HOST).and_then(|value| value.to_str().ok());
    match host {
        Some(host) => authority_of(source) != Some(host),
        None => true,
    }
}

fn authority_of(url: &str) -> Option<&str> {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    without_scheme.split('/').next().filter(|a| !a.is_empty())
}

fn deny(request: &Request, denial: Denial, credentials: CredentialSources) -> Response {
    let headers = request.headers();
    match denial {
        Denial::Forbidden(message) => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": message })),
        )
            .into_response(),
        Denial::Unauthenticated if *request.method() == Method::GET && prefers_html(headers) => {
            let target = request
                .uri()
                .path_and_query()
                .map(|pq| pq.as_str())
                .unwrap_or("/");
            Redirect::to(&format!("/login?next={}", percent_encode_path(target))).into_response()
        }
        Denial::Unauthenticated => {
            let mut response = (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Authentication required" })),
            )
                .into_response();
            if credentials == CredentialSources::SessionOrBasic
                && !headers.contains_key("sec-fetch-mode")
            {
                response.headers_mut().insert(
                    WWW_AUTHENTICATE,
                    HeaderValue::from_static("Basic realm=\"Foxing Library\", charset=\"UTF-8\""),
                );
            }
            response
        }
    }
}
