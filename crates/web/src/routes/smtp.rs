use crate::extract::Checked;
use crate::components::SmtpPage;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::response::{Html, IntoResponse, Redirect};
use axum::Json;
use domain::SmtpEncryption;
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
    Checked(Query(params)): Checked<Query<SmtpQueryParams>>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let config = state.get_smtp_config_use_case.execute().await?;
    let saved = params.saved.is_some();
    let html = view! {
        <SmtpPage config=config saved=saved lang=lang />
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
    Checked(axum::Form(payload)): Checked<axum::Form<SmtpFormPayload>>,
) -> Result<impl IntoResponse, AppError> {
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
        .await?;

    Ok(Redirect::to("/settings/smtp?saved=1"))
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
        .execute(override_cfg, &payload.test_recipient)
        .await?;

    Ok(Json(TestSmtpResponse {
        success: true,
        message: format!("E-mail de test envoyé avec succès vers '{}' !", payload.test_recipient),
    }))
}
