use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use base64::prelude::*;
use domain::{DomainError, User, UserPublicProfile, UserRole};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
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

pub async fn extract_authenticated_user(headers: &HeaderMap, state: &AppState) -> Result<Option<User>, DomainError> {
    if let Some(auth_val) = headers.get(AUTHORIZATION).and_then(|h| h.to_str().ok()) {
        if let Some(basic) = auth_val.strip_prefix("Basic ") {
            if let Ok(decoded_bytes) = BASE64_STANDARD.decode(basic.trim()) {
                if let Ok(decoded_str) = String::from_utf8(decoded_bytes) {
                    if let Some((username, password)) = decoded_str.split_once(':') {
                        let user = state
                            .authenticate_user_use_case
                            .execute(username, password)
                            .await?;
                        return Ok(Some(user));
                    }
                }
            }
        }
    }

    if let Some(cookie_header) = headers.get(COOKIE).and_then(|h| h.to_str().ok()) {
        for cookie in cookie_header.split(';') {
            let cookie = cookie.trim();
            if let Some(username) = cookie.strip_prefix("calibre_user=") {
                let clean_username = username.trim();
                if !clean_username.is_empty() {
                    if let Some(user) = state.user_repo.get_by_username(clean_username).await? {
                        return Ok(Some(user));
                    }
                }
            }
        }
    }

    Ok(None)
}

pub async fn authenticate_request(headers: &HeaderMap, state: &AppState) -> Result<Option<User>, DomainError> {
    let count = state.user_repo.count().await?;
    if count == 0 {
        return Ok(None);
    }

    let user = extract_authenticated_user(headers, state).await?;
    if let Some(u) = user {
        Ok(Some(u))
    } else {
        Err(DomainError::AuthenticationError(
            "Authentication required".to_string(),
        ))
    }
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginPayload>,
) -> Result<impl IntoResponse, AppError> {
    let user = state
        .authenticate_user_use_case
        .execute(&payload.username, &payload.password)
        .await?;

    let profile = UserPublicProfile::from(&user);
    let mut response_headers = HeaderMap::new();
    let cookie_val = format!(
        "calibre_user={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000",
        user.username
    );
    response_headers.insert(SET_COOKIE, cookie_val.parse().unwrap());

    Ok((response_headers, Json(profile)))
}

pub async fn logout() -> impl IntoResponse {
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        SET_COOKIE,
        "calibre_user=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0".parse().unwrap(),
    );
    (response_headers, Json(serde_json::json!({ "status": "logged_out" })))
}

pub async fn current_user(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    let users_count = state.user_repo.count().await?;
    let maybe_user = extract_authenticated_user(&headers, &state).await?;

    match maybe_user {
        Some(user) => Ok(Json(AuthStatusResponse {
            authenticated: true,
            user: Some(UserPublicProfile::from(&user)),
            users_exist: users_count > 0,
        })),
        None => Ok(Json(AuthStatusResponse {
            authenticated: false,
            user: None,
            users_exist: users_count > 0,
        })),
    }
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RegisterPayload>,
) -> Result<impl IntoResponse, AppError> {
    let count = state.user_repo.count().await?;
    let role = if count == 0 {
        UserRole::Admin
    } else {
        let caller = extract_authenticated_user(&headers, &state)
            .await?
            .ok_or_else(|| DomainError::AuthenticationError("Authentication required to register users".to_string()))?;

        if caller.role != UserRole::Admin {
            return Err(DomainError::AuthorizationError("Only administrators can register users".to_string()).into());
        }

        payload.role.unwrap_or(UserRole::Member)
    };

    let user = state
        .create_user_use_case
        .execute(payload.username, payload.password, role)
        .await?;

    let profile = UserPublicProfile::from(&user);
    Ok((StatusCode::CREATED, Json(profile)))
}
