use crate::extract::Checked;
use crate::components::language_switch::return_target;
use crate::components::devices_page::{DeviceDraft, DevicesPage, DEVICES_SETTINGS_PATH};
use crate::components::form_notice::form_error_message;
use crate::error::client_error_status;
use crate::extract::RejectedInput;
use crate::security::prefers_html;
use axum::extract::rejection::FormRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use domain::DomainError;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Redirect};
use axum::Form;
use axum::Json;
use domain::{Device, DeviceKind};
use leptos::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateDeviceRequest {
    pub name: String,
    pub email: String,
    pub kind: String,
}

pub async fn list_devices(
    State(state): State<AppState>,
) -> Result<Json<Vec<Device>>, AppError> {
    let devices = state.list_devices_use_case.execute().await?;
    Ok(Json(devices))
}

pub async fn create_device_json(
    State(state): State<AppState>,
    Checked(Json(payload)): Checked<Json<CreateDeviceRequest>>,
) -> Result<impl IntoResponse, AppError> {
    let device = create_device(&state, payload).await?;
    Ok((StatusCode::CREATED, Json(device)))
}

pub async fn create_device_form(
    State(state): State<AppState>,
    headers: HeaderMap,
    lang: Language,
    form: Result<Form<CreateDeviceRequest>, FormRejection>,
) -> Result<Response, AppError> {
    let wants_page = prefers_html(&headers);
    let payload = match form {
        Ok(Form(payload)) => payload,
        Err(_) if wants_page => {
            let message = lang.form_incomplete().to_string();
            return devices_page_with_error(&state, lang, message, DeviceDraft::default(), StatusCode::BAD_REQUEST).await;
        }
        Err(rejection) => return Ok(RejectedInput::from_rejection(rejection).into_response()),
    };
    let draft = DeviceDraft {
        name: payload.name.clone(),
        email: payload.email.clone(),
        kind: payload.kind.clone(),
    };
    match create_device(&state, payload).await {
        Ok(_) => Ok(Redirect::to(DEVICES_SETTINGS_PATH).into_response()),
        Err(DomainError::Conflict(_)) if wants_page => {
            let message = lang.device_already_registered().to_string();
            devices_page_with_error(&state, lang, message, draft, StatusCode::CONFLICT).await
        }
        Err(error) if wants_page => match client_error_status(&error) {
            Some(status) => {
                let message = form_error_message(lang, &error);
                devices_page_with_error(&state, lang, message, draft, status).await
            }
            None => Err(error.into()),
        },
        Err(error) => Err(error.into()),
    }
}

async fn create_device(state: &AppState, payload: CreateDeviceRequest) -> Result<Device, DomainError> {
    let kind = DeviceKind::parse(&payload.kind)?;
    state
        .create_device_use_case
        .execute(payload.name, payload.email, kind)
        .await
}

async fn devices_page_with_error(
    state: &AppState,
    lang: Language,
    message: String,
    draft: DeviceDraft,
    status: StatusCode,
) -> Result<Response, AppError> {
    let devices = state.list_devices_use_case.execute().await?;
    let html = view! {
        <DevicesPage devices=devices lang=lang error=Some(message) draft=draft />
    }
    .to_html();
    Ok((status, Html(html)).into_response())
}

pub async fn delete_device(
    State(state): State<AppState>,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<impl IntoResponse, AppError> {
    let deleted = state.delete_device_use_case.execute(id).await?;
    if deleted {
        Ok(axum::http::StatusCode::NO_CONTENT)
    } else {
        Err(domain::DomainError::NotFound(format!("Device '{id}' not found")).into())
    }
}

pub async fn delete_device_form(
    State(state): State<AppState>,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<Redirect, AppError> {
    state.delete_device_use_case.execute(id).await?;
    Ok(Redirect::to(DEVICES_SETTINGS_PATH))
}

pub async fn redirect_to_devices_settings() -> Redirect {
    Redirect::to(DEVICES_SETTINGS_PATH)
}

use crate::i18n::Language;

pub async fn render_devices_settings_page(
    State(state): State<AppState>,
    uri: axum::http::Uri,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let devices = state.list_devices_use_case.execute().await?;
    let html = view! {
        <DevicesPage devices=devices lang=lang return_to=return_target(&uri) />
    }
    .to_html();
    Ok(Html(html))
}
