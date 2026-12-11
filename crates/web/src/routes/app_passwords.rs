use crate::components::account_page::AccountPage;
use crate::components::app_passwords_section::{AppPasswordsPanel, IssuedSecret};
use crate::components::users_page::ACCOUNT_PATH;
use crate::error::AppError;
use crate::extract::Checked;
use crate::i18n::Language;
use crate::security::CurrentUser;
use crate::state::AppState;
use axum::extract::rejection::FormRejection;
use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form};
use domain::{DomainError, User};
use leptos::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateAppPasswordForm {
    pub label: Option<String>,
}

fn signed_in(CurrentUser(user): CurrentUser) -> Result<User, AppError> {
    user.ok_or_else(|| {
        AppError(DomainError::AuthenticationError(
            "Authentication required".to_string(),
        ))
    })
}

async fn account_with_panel(
    state: &AppState,
    user: User,
    lang: Language,
    status: StatusCode,
    issued: Option<IssuedSecret>,
    error: Option<String>,
) -> Result<Response, AppError> {
    let panel = AppPasswordsPanel {
        entries: state.manage_app_passwords_use_case.list(&user).await?,
        issued,
        error,
        revoked: false,
    };
    let html = view! { <AccountPage user=user lang=lang app_passwords=panel /> }.to_html();
    let mut response = (status, Html(html)).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

pub async fn create_app_password_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    form: Result<Form<CreateAppPasswordForm>, FormRejection>,
) -> Result<Response, AppError> {
    let user = signed_in(current)?;
    let label = form.ok().and_then(|Form(payload)| payload.label);
    let Some(label) = label else {
        let message = lang.app_password_label_rules().to_string();
        return account_with_panel(
            &state,
            user,
            lang,
            StatusCode::BAD_REQUEST,
            None,
            Some(message),
        )
        .await;
    };
    match state
        .manage_app_passwords_use_case
        .create(&user, &label)
        .await
    {
        Ok(issued) => {
            let secret = IssuedSecret {
                label: issued.app_password.label,
                secret: issued.secret.grouped(),
            };
            account_with_panel(&state, user, lang, StatusCode::CREATED, Some(secret), None).await
        }
        Err(DomainError::ValidationError(_)) => {
            let message = lang.app_password_label_rules().to_string();
            account_with_panel(
                &state,
                user,
                lang,
                StatusCode::BAD_REQUEST,
                None,
                Some(message),
            )
            .await
        }
        Err(DomainError::Conflict(_)) => {
            let message = lang.app_password_limit_reached().to_string();
            account_with_panel(
                &state,
                user,
                lang,
                StatusCode::CONFLICT,
                None,
                Some(message),
            )
            .await
        }
        Err(error) => Err(error.into()),
    }
}

pub async fn revoke_app_password_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<Response, AppError> {
    let user = signed_in(current)?;
    match state.manage_app_passwords_use_case.revoke(&user, id).await {
        Ok(()) => Ok(Redirect::to(&format!(
            "{ACCOUNT_PATH}?status=app-password-revoked#app-passwords"
        ))
        .into_response()),
        Err(DomainError::NotFound(_)) => {
            let message = lang.app_password_gone().to_string();
            account_with_panel(
                &state,
                user,
                lang,
                StatusCode::NOT_FOUND,
                None,
                Some(message),
            )
            .await
        }
        Err(error) => Err(error.into()),
    }
}
