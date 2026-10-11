use crate::extract::Checked;
use crate::components::devices_page::DevicesPage;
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
    pub kind: Option<String>,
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
    let kind = payload
        .kind
        .as_deref()
        .map(DeviceKind::parse)
        .transpose()?
        .unwrap_or(DeviceKind::Generic);
    let device = state
        .create_device_use_case
        .execute(payload.name, payload.email, kind)
        .await?;
    Ok((axum::http::StatusCode::CREATED, Json(device)))
}

pub async fn create_device_form(
    State(state): State<AppState>,
    Checked(Form(payload)): Checked<Form<CreateDeviceRequest>>,
) -> Result<Redirect, AppError> {
    let kind = payload
        .kind
        .as_deref()
        .map(DeviceKind::parse)
        .transpose()?
        .unwrap_or(DeviceKind::Generic);
    state
        .create_device_use_case
        .execute(payload.name, payload.email, kind)
        .await?;
    Ok(Redirect::to("/settings/devices"))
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
    Ok(Redirect::to("/settings/devices"))
}

use crate::i18n::Language;

pub async fn render_devices_settings_page(
    State(state): State<AppState>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let devices = state.list_devices_use_case.execute().await?;
    let html = view! {
        <DevicesPage devices=devices lang=lang />
    }
    .to_html();
    Ok(Html(html))
}
