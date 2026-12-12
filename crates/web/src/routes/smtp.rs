use crate::components::form_notice::{form_error_message, FormRefusal};
use crate::components::language_switch::return_target;
use crate::components::smtp_page::{SmtpDraft, SmtpField};
use crate::components::SmtpPage;
use crate::error::client_error_status;
use crate::error::AppError;
use crate::extract::Checked;
use crate::extract::RejectedInput;
use crate::security::prefers_html;
use crate::state::AppState;
use axum::extract::rejection::FormRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::response::{Html, IntoResponse, Redirect};
use axum::Json;
use domain::SmtpEncryption;
use domain::{DomainError, InputField};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Deserialize)]
pub struct SmtpQueryParams {
    pub saved: Option<String>,
}

use crate::i18n::Language;

pub async fn render_smtp_settings(
    State(state): State<AppState>,
    uri: axum::http::Uri,
    Checked(Query(params)): Checked<Query<SmtpQueryParams>>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let config = state.get_smtp_config_use_case.execute().await?;
    let saved = params.saved.is_some();
    let html = view! {
        <SmtpPage config=config saved=saved lang=lang return_to=return_target(&uri) />
    }
    .to_html();
    Ok(Html(html))
}

#[derive(Deserialize)]
pub struct SmtpFormPayload {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub encryption: String,
    pub sender_email: String,
    pub sender_name: Option<String>,
}

use application::{SaveSmtpConfigInput, SmtpPasswordInput};

pub async fn handle_save_smtp_form(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    form: Result<axum::Form<SmtpFormPayload>, FormRejection>,
) -> Result<Response, AppError> {
    let wants_page = prefers_html(&headers);
    let payload = match form {
        Ok(axum::Form(payload)) => payload,
        Err(_) if wants_page => {
            let refusal =
                FormRefusal::new(lang.smtp_port_invalid().to_string(), vec![SmtpField::Port]);
            return smtp_page_with_error(&state, lang, refusal, None, StatusCode::BAD_REQUEST)
                .await;
        }
        Err(rejection) => return Ok(RejectedInput::from_rejection(rejection).into_response()),
    };
    let draft = SmtpDraft {
        host: payload.host.clone(),
        port: payload.port.to_string(),
        username: payload.username.clone(),
        encryption: payload.encryption.clone(),
        sender_email: payload.sender_email.clone(),
        sender_name: payload.sender_name.clone(),
    };
    match save_smtp_form(&state, payload).await {
        Ok(()) => Ok(Redirect::to("/settings/smtp?saved=1").into_response()),
        Err(error) if wants_page => match client_error_status(&error) {
            Some(status) => {
                let refusal = FormRefusal::new(
                    form_error_message(lang, &error),
                    refused_smtp_field(&error).into_iter().collect(),
                );
                smtp_page_with_error(&state, lang, refusal, Some(draft), status).await
            }
            None => Err(error.into()),
        },
        Err(error) => Err(error.into()),
    }
}

async fn save_smtp_form(state: &AppState, payload: SmtpFormPayload) -> Result<(), DomainError> {
    let encryption = SmtpEncryption::from_str(&payload.encryption)?;
    state
        .save_smtp_config_use_case
        .execute(SaveSmtpConfigInput {
            host: payload.host,
            port: payload.port,
            username: payload.username,
            password: SmtpPasswordInput::from_submitted(payload.password),
            encryption,
            sender_email: payload.sender_email,
            sender_name: payload.sender_name,
        })
        .await
        .map(|_| ())
}

fn refused_smtp_field(error: &DomainError) -> Option<SmtpField> {
    match error {
        DomainError::InvalidInput(invalid) => match invalid.field {
            InputField::SmtpHost => Some(SmtpField::Host),
            InputField::SmtpPort => Some(SmtpField::Port),
            InputField::SmtpUsername => Some(SmtpField::Username),
            InputField::SmtpPassword => Some(SmtpField::Password),
            InputField::SenderEmail | InputField::EmailAddress => Some(SmtpField::SenderEmail),
            InputField::BookTitle
            | InputField::Author
            | InputField::BookDescription
            | InputField::DeviceName
            | InputField::Series
            | InputField::SeriesIndex
            | InputField::Tag
            | InputField::Publisher
            | InputField::PublicationDate
            | InputField::Language
            | InputField::Identifier
            | InputField::ShelfName => None,
        },
        DomainError::ValidationError(_) => Some(SmtpField::Encryption),
        _ => None,
    }
}

async fn smtp_page_with_error(
    state: &AppState,
    lang: Language,
    refusal: FormRefusal<SmtpField>,
    draft: Option<SmtpDraft>,
    status: StatusCode,
) -> Result<Response, AppError> {
    let config = state.get_smtp_config_use_case.execute().await?;
    let html = view! {
        <SmtpPage config=config saved=false lang=lang error=Some(refusal) draft=draft />
    }
    .to_html();
    Ok((status, Html(html)).into_response())
}

#[derive(Serialize)]
pub struct SmtpConfigDto {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub encryption: String,
    pub sender_email: String,
    pub sender_name: Option<String>,
    pub is_configured: bool,
}

pub async fn get_smtp_config_api(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let config = state.get_smtp_config_use_case.execute().await?;
    match config {
        Some(c) => Ok(Json(SmtpConfigDto {
            host: c.host,
            port: c.port,
            username: c.username,
            encryption: c.encryption.to_string(),
            sender_email: c.sender_email.to_string(),
            sender_name: c.sender_name,
            is_configured: true,
        })),
        None => Ok(Json(SmtpConfigDto {
            host: "smtp.gmail.com".to_string(),
            port: 587,
            username: "".to_string(),
            encryption: "STARTTLS".to_string(),
            sender_email: "".to_string(),
            sender_name: Some("Foxing".to_string()),
            is_configured: false,
        })),
    }
}

#[derive(Deserialize)]
pub struct TestSmtpRequest {
    pub test_recipient: String,
    pub override_config: Option<SmtpFormPayload>,
}

#[derive(Serialize)]
pub struct TestSmtpResponse {
    pub success: bool,
    pub message: String,
}

pub async fn test_smtp_api(
    State(state): State<AppState>,
    lang: Language,
    Checked(Json(payload)): Checked<Json<TestSmtpRequest>>,
) -> Result<impl IntoResponse, AppError> {
    let override_cfg = match payload.override_config {
        Some(raw) => Some(
            state
                .save_smtp_config_use_case
                .resolve(SaveSmtpConfigInput {
                    encryption: SmtpEncryption::from_str(&raw.encryption)?,
                    host: raw.host,
                    port: raw.port,
                    username: raw.username,
                    password: SmtpPasswordInput::from_submitted(raw.password),
                    sender_email: raw.sender_email,
                    sender_name: raw.sender_name,
                })
                .await?,
        ),
        None => None,
    };

    state
        .test_smtp_connection_use_case
        .execute(override_cfg, &payload.test_recipient, lang.message_locale())
        .await?;

    Ok(Json(TestSmtpResponse {
        success: true,
        message: lang.smtp_test_sent(&payload.test_recipient),
    }))
}
