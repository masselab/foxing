use crate::client_address::SignInSource;
use crate::extract::Checked;
use crate::components::form_notice::FormRefusal;
use crate::components::login_page::LoginField;
use crate::components::LoginPage;
use crate::error::AppError;
use crate::i18n::Language;
use crate::security::{is_safe_redirect_target, session_token_from, CurrentUser};
use crate::state::AppState;
use application::AdminBootstrapOutcome;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Query, State};
use axum::http::header::{RETRY_AFTER, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Json};
use domain::{DomainError, UserPublicProfile, UserRole};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct LoginFormPayload {
    pub username: Option<String>,
    pub password: Option<String>,
    pub next: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct LoginPageQuery {
    pub next: Option<String>,
}

#[derive(Deserialize)]
pub struct RegisterPayload {
    pub username: String,
    pub password: String,
    pub role: Option<UserRole>,
}

#[derive(Serialize)]
pub struct AuthStatusResponse {
    pub authenticated: bool,
    pub user: Option<UserPublicProfile>,
    pub users_exist: bool,
}

fn with_cookie(mut response: Response, cookie: &str) -> Result<Response, AppError> {
    let value = HeaderValue::from_str(cookie)
        .map_err(|e| DomainError::SecurityError(format!("Invalid cookie header: {e}")))?;
    response.headers_mut().insert(SET_COOKIE, value);
    Ok(response)
}

fn safe_next(next: Option<String>) -> String {
    next.filter(|target| is_safe_redirect_target(target))
        .unwrap_or_else(|| "/".to_string())
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    SignInSource(client): SignInSource,
    Checked(Json(payload)): Checked<Json<LoginPayload>>,
) -> Result<Response, AppError> {
    let issued = state
        .login_use_case
        .execute(&payload.username, &payload.password, client)
        .await?;
    let response = Json(UserPublicProfile::from(&issued.user)).into_response();
    with_cookie(response, &state.security.session_cookie(issued.token.as_str(), &headers))
}

fn render_login(lang: Language, next: &str, username: String, error: Option<FormRefusal<LoginField>>) -> Html<String> {
    let next = next.to_string();
    let rendered = view! { <LoginPage lang=lang next=next error=error username=username /> }.to_html();
    Html(rendered)
}

pub async fn render_login_page(
    Checked(Query(query)): Checked<Query<LoginPageQuery>>,
    lang: Language,
) -> Html<String> {
    render_login(lang, &safe_next(query.next), String::new(), None)
}

fn missing_login_fields(username: &Option<String>, password: &Option<String>) -> Vec<LoginField> {
    [(LoginField::Username, username.is_none()), (LoginField::Password, password.is_none())]
        .into_iter()
        .filter_map(|(field, missing)| missing.then_some(field))
        .collect()
}

pub async fn login_form(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    SignInSource(client): SignInSource,
    form: Result<Form<LoginFormPayload>, FormRejection>,
) -> Result<Response, AppError> {
    let Ok(Form(payload)) = form else {
        let refusal = FormRefusal::new(lang.login_form_incomplete().to_string(), Vec::new());
        return Ok((StatusCode::BAD_REQUEST, render_login(lang, "/", String::new(), Some(refusal))).into_response());
    };
    let next = safe_next(payload.next);
    let (Some(username), Some(password)) = (&payload.username, &payload.password) else {
        let missing = missing_login_fields(&payload.username, &payload.password);
        let refusal = FormRefusal::new(lang.login_form_incomplete().to_string(), missing);
        let typed = payload.username.unwrap_or_default();
        return Ok((StatusCode::BAD_REQUEST, render_login(lang, &next, typed, Some(refusal))).into_response());
    };
    let refused = |message: String, fields: Vec<LoginField>| {
        render_login(lang, &next, username.clone(), Some(FormRefusal::new(message, fields)))
    };
    match state
        .login_use_case
        .execute(username, password, client)
        .await
    {
        Ok(issued) => with_cookie(
            Redirect::to(&next).into_response(),
            &state.security.session_cookie(issued.token.as_str(), &headers),
        ),
        Err(DomainError::AuthenticationError(_)) => {
            let message = lang.login_invalid_credentials().to_string();
            Ok((
                StatusCode::UNAUTHORIZED,
                refused(message, vec![LoginField::Username, LoginField::Password]),
            )
                .into_response())
        }
        Err(DomainError::TooManyAttempts {
            retry_after_seconds,
        }) => {
            let message = lang.login_too_many_attempts(retry_after_seconds.div_ceil(60));
            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                refused(message, Vec::new()),
            )
                .into_response();
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
            Ok(response)
        }
        Err(DomainError::ServiceBusy {
            retry_after_seconds,
        }) => {
            let message = lang.login_busy().to_string();
            let mut response = (
                StatusCode::SERVICE_UNAVAILABLE,
                refused(message, Vec::new()),
            )
                .into_response();
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
            Ok(response)
        }
        Err(other) => Err(other.into()),
    }
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, AppError> {
    if let Some(token) = session_token_from(&headers) {
        state.logout_use_case.execute(&token).await?;
    }
    let response = Json(serde_json::json!({ "status": "logged_out" })).into_response();
    with_cookie(response, &state.security.expired_session_cookie(&headers))
}

pub async fn current_user(
    State(state): State<AppState>,
    Extension(CurrentUser(user)): Extension<CurrentUser>,
) -> Result<impl IntoResponse, AppError> {
    let users_exist = state.account_directory_use_case.has_accounts().await?;
    Ok(Json(AuthStatusResponse {
        authenticated: user.is_some(),
        user: user.as_ref().map(UserPublicProfile::from),
        users_exist,
    }))
}

pub async fn register(
    State(state): State<AppState>,
    Extension(CurrentUser(caller)): Extension<CurrentUser>,
    Checked(Json(payload)): Checked<Json<RegisterPayload>>,
) -> Result<impl IntoResponse, AppError> {
    if !state.account_directory_use_case.has_accounts().await? {
        let outcome = state
            .bootstrap_admin_use_case
            .execute(&payload.username, &payload.password)
            .await?;
        if let AdminBootstrapOutcome::Created(admin) = outcome {
            return Ok((StatusCode::CREATED, Json(UserPublicProfile::from(&admin))));
        }
    }

    let caller = caller.ok_or_else(|| {
        DomainError::AuthenticationError("Authentication required to register users".to_string())
    })?;
    if caller.role != UserRole::Admin {
        return Err(DomainError::AuthorizationError(
            "Only administrators can register users".to_string(),
        )
        .into());
    }

    let user = state
        .create_user_use_case
        .execute(
            payload.username,
            payload.password,
            payload.role.unwrap_or(UserRole::Member),
        )
        .await?;

    Ok((StatusCode::CREATED, Json(UserPublicProfile::from(&user))))
}
