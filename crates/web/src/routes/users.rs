use crate::components::account_page::{AccountField, AccountPage};
use crate::components::app_passwords_section::AppPasswordsPanel;
use crate::components::form_notice::FormRefusal;
use crate::components::language_switch::return_target;
use crate::components::users_page::{
    UserDraft, UserField, UsersPage, ACCOUNT_PATH, USERS_SETTINGS_PATH,
};
use crate::error::AppError;
use crate::extract::Checked;
use crate::i18n::Language;
use crate::routes::hardcover;
use crate::security::{session_token_from, CurrentUser};
use crate::state::AppState;
use application::validate_password;
use axum::extract::rejection::FormRejection;
use axum::extract::{Path, Query, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Extension, Form};
use domain::{DomainError, User, UserRole};
use leptos::prelude::*;
use serde::Deserialize;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Deserialize, Default)]
pub struct StatusQuery {
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateUserForm {
    pub username: Option<String>,
    pub password: Option<String>,
    pub role: Option<String>,
}

#[derive(Deserialize)]
pub struct RoleForm {
    pub role: String,
}

#[derive(Deserialize)]
pub struct PasswordForm {
    pub password: String,
}

#[derive(Deserialize)]
pub struct ChangePasswordForm {
    pub current_password: Option<String>,
    pub new_password: Option<String>,
    pub confirm_password: Option<String>,
}

fn redirect_with_status(path: &str, status: &str) -> Response {
    Redirect::to(&format!("{path}?status={status}")).into_response()
}

pub async fn render_users_page(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Query(query)): Checked<Query<StatusQuery>>,
    uri: Uri,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let actor = current.signed_in()?;
    let users = state.manage_users_use_case.list().await?;
    let return_to = return_target(&uri);
    Ok(Html(
        view! {
            <UsersPage users=users actor_id=actor.id lang=lang return_to=return_to status=query.status />
        }
        .to_html(),
    ))
}

async fn users_page_refusal(
    state: &AppState,
    actor: &User,
    lang: Language,
    status: StatusCode,
    refusal: FormRefusal<UserField>,
    draft: UserDraft,
) -> Result<Response, AppError> {
    let users = state.manage_users_use_case.list().await?;
    let html = view! {
        <UsersPage users=users actor_id=actor.id lang=lang error=Some(refusal) draft=draft />
    }
    .to_html();
    Ok((status, Html(html)).into_response())
}

fn row_refusal(lang: Language, error: &DomainError) -> Option<(StatusCode, String)> {
    match error {
        DomainError::Conflict(_) => {
            Some((StatusCode::CONFLICT, lang.users_last_admin().to_string()))
        }
        DomainError::NotFound(_) => Some((StatusCode::NOT_FOUND, lang.users_gone().to_string())),
        DomainError::AuthorizationError(_) => Some((
            StatusCode::FORBIDDEN,
            lang.users_own_account_refused().to_string(),
        )),
        DomainError::ValidationError(_) => {
            Some((StatusCode::BAD_REQUEST, lang.password_rules().to_string()))
        }
        _ => None,
    }
}

async fn finish_row_action(
    state: &AppState,
    actor: &User,
    lang: Language,
    outcome: Result<(), DomainError>,
    status: &str,
) -> Result<Response, AppError> {
    match outcome {
        Ok(()) => Ok(redirect_with_status(USERS_SETTINGS_PATH, status)),
        Err(error) => match row_refusal(lang, &error) {
            Some((code, message)) => {
                let refusal = FormRefusal::new(message, Vec::new());
                users_page_refusal(state, actor, lang, code, refusal, UserDraft::default()).await
            }
            None => Err(error.into()),
        },
    }
}

pub async fn create_user_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    form: Result<Form<CreateUserForm>, FormRejection>,
) -> Result<Response, AppError> {
    let actor = current.signed_in()?;
    let refuse = |status, message: &str, fields, draft| {
        let refusal = FormRefusal::new(message.to_string(), fields);
        users_page_refusal(&state, &actor, lang, status, refusal, draft)
    };
    let Ok(Form(payload)) = form else {
        return refuse(
            StatusCode::BAD_REQUEST,
            lang.form_incomplete(),
            Vec::new(),
            UserDraft::default(),
        )
        .await;
    };
    let draft = UserDraft {
        username: payload.username.clone().unwrap_or_default(),
        role: payload.role.clone().unwrap_or_default(),
    };
    let (Some(username), Some(password)) = (payload.username, payload.password) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            lang.form_incomplete(),
            Vec::new(),
            draft,
        )
        .await;
    };
    let Ok(role) = UserRole::from_str(payload.role.as_deref().unwrap_or("member")) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            lang.form_incomplete(),
            vec![UserField::Role],
            draft,
        )
        .await;
    };
    if validate_password(&password).is_err() {
        return refuse(
            StatusCode::BAD_REQUEST,
            lang.password_rules(),
            vec![UserField::Password],
            draft,
        )
        .await;
    }
    match state
        .manage_users_use_case
        .create(username, password, role)
        .await
    {
        Ok(_) => Ok(redirect_with_status(USERS_SETTINGS_PATH, "created")),
        Err(DomainError::Conflict(_)) => {
            refuse(
                StatusCode::CONFLICT,
                lang.users_username_taken(),
                vec![UserField::Username],
                draft,
            )
            .await
        }
        Err(DomainError::ValidationError(_)) => {
            refuse(
                StatusCode::BAD_REQUEST,
                lang.users_username_rules(),
                vec![UserField::Username],
                draft,
            )
            .await
        }
        Err(error) => Err(error.into()),
    }
}

pub async fn change_role_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Form(payload)): Checked<Form<RoleForm>>,
) -> Result<Response, AppError> {
    let actor = current.signed_in()?;
    let role = UserRole::from_str(&payload.role)?;
    let outcome = state
        .manage_users_use_case
        .change_role(&actor, id, role)
        .await
        .map(|_| ());
    finish_row_action(&state, &actor, lang, outcome, "role").await
}

pub async fn reset_password_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Form(payload)): Checked<Form<PasswordForm>>,
) -> Result<Response, AppError> {
    let actor = current.signed_in()?;
    let outcome = state
        .manage_users_use_case
        .reset_password(&actor, id, &payload.password)
        .await;
    finish_row_action(&state, &actor, lang, outcome, "password").await
}

pub async fn delete_user_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: Language,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<Response, AppError> {
    let actor = current.signed_in()?;
    let outcome = state.manage_users_use_case.delete(&actor, id).await;
    finish_row_action(&state, &actor, lang, outcome, "deleted").await
}

pub async fn render_account_page(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Query(query)): Checked<Query<StatusQuery>>,
    uri: Uri,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let user = current.signed_in()?;
    let status = query.status.as_deref();
    let password_changed = status == Some("password");
    let mut app_passwords =
        AppPasswordsPanel::listing(state.manage_app_passwords_use_case.list(&user).await?);
    app_passwords.revoked = status == Some("app-password-revoked");
    let return_to = return_target(&uri);
    let hardcover = hardcover::hardcover_view(&state, &user, status).await?;
    Ok(Html(
        view! {
            <AccountPage
                user=user
                lang=lang
                return_to=return_to
                password_changed=password_changed
                app_passwords=app_passwords
                hardcover=hardcover
            />
        }
        .to_html(),
    ))
}

async fn account_refusal(
    state: &AppState,
    user: User,
    lang: Language,
    status: StatusCode,
    message: String,
    fields: Vec<AccountField>,
) -> Result<Response, AppError> {
    let refusal = FormRefusal::new(message, fields);
    let app_passwords =
        AppPasswordsPanel::listing(state.manage_app_passwords_use_case.list(&user).await?);
    let hardcover = hardcover::hardcover_view(state, &user, None).await?;
    let html = view! {
        <AccountPage user=user lang=lang error=Some(refusal) app_passwords=app_passwords hardcover=hardcover />
    }
    .to_html();
    Ok((status, Html(html)).into_response())
}

fn with_retry_after(mut response: Response, retry_after_seconds: u64) -> Response {
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(retry_after_seconds));
    response
}

pub async fn change_own_password_form(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    headers: HeaderMap,
    lang: Language,
    form: Result<Form<ChangePasswordForm>, FormRejection>,
) -> Result<Response, AppError> {
    let user = current.signed_in()?;
    let fields = form.ok().map(|Form(payload)| {
        (
            payload.current_password,
            payload.new_password,
            payload.confirm_password,
        )
    });
    let Some((Some(current_password), Some(new_password), Some(confirm_password))) = fields else {
        let message = lang.form_incomplete().to_string();
        return account_refusal(
            &state,
            user,
            lang,
            StatusCode::BAD_REQUEST,
            message,
            Vec::new(),
        )
        .await;
    };
    if validate_password(&new_password).is_err() {
        let message = lang.password_rules().to_string();
        let fields = vec![AccountField::NewPassword];
        return account_refusal(&state, user, lang, StatusCode::BAD_REQUEST, message, fields).await;
    }
    if new_password != confirm_password {
        let message = lang.account_passwords_differ().to_string();
        let fields = vec![AccountField::ConfirmPassword];
        return account_refusal(&state, user, lang, StatusCode::BAD_REQUEST, message, fields).await;
    }
    let session_token = session_token_from(&headers);
    let outcome = state
        .change_own_password_use_case
        .execute(
            &user,
            &current_password,
            &new_password,
            session_token.as_deref(),
        )
        .await;
    match outcome {
        Ok(()) => Ok(redirect_with_status(ACCOUNT_PATH, "password")),
        Err(DomainError::AuthenticationError(_)) => {
            let message = lang.account_wrong_password().to_string();
            let fields = vec![AccountField::CurrentPassword];
            account_refusal(&state, user, lang, StatusCode::FORBIDDEN, message, fields).await
        }
        Err(DomainError::TooManyAttempts {
            retry_after_seconds,
        }) => {
            let message = lang.login_too_many_attempts(retry_after_seconds.div_ceil(60));
            let response = account_refusal(
                &state,
                user,
                lang,
                StatusCode::TOO_MANY_REQUESTS,
                message,
                Vec::new(),
            )
            .await?;
            Ok(with_retry_after(response, retry_after_seconds))
        }
        Err(DomainError::ServiceBusy {
            retry_after_seconds,
        }) => {
            let message = lang.login_busy().to_string();
            let response = account_refusal(
                &state,
                user,
                lang,
                StatusCode::SERVICE_UNAVAILABLE,
                message,
                Vec::new(),
            )
            .await?;
            Ok(with_retry_after(response, retry_after_seconds))
        }
        Err(error) => Err(error.into()),
    }
}
