use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect};
use axum::Json;
use domain::PluginConfig;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
pub struct SavePluginConfigJsonPayload {
    pub enabled: bool,
    pub config: HashMap<String, serde_json::Value>,
}

pub async fn list_plugins(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let plugins = state.list_plugins_use_case.execute().await?;
    Ok(Json(plugins))
}

pub async fn get_plugin_config(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let detail = state.get_plugin_config_use_case.execute(&id, true).await?;
    Ok(Json(detail))
}

pub async fn save_plugin_config_json(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<SavePluginConfigJsonPayload>,
) -> Result<impl IntoResponse, AppError> {
    let config = PluginConfig::new(payload.config);
    state
        .save_plugin_config_use_case
        .execute(&id, payload.enabled, config)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn save_plugin_config_form(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Form(raw_form): Form<HashMap<String, String>>,
) -> Result<impl IntoResponse, AppError> {
    let enabled = raw_form.get("enabled").map(|v| v == "on" || v == "true" || v == "1").unwrap_or(false);
    let mut config_values = HashMap::new();

    for (k, v) in raw_form {
        if k == "enabled" {
            continue;
        }
        let trimmed = v.trim();
        if trimmed == "true" || trimmed == "false" {
            config_values.insert(k, serde_json::json!(trimmed == "true"));
        } else if let Ok(num) = trimmed.parse::<f64>() {
            config_values.insert(k, serde_json::json!(num));
        } else if trimmed.contains('\n') {
            let lines: Vec<String> = trimmed
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            config_values.insert(k, serde_json::json!(lines));
        } else {
            config_values.insert(k, serde_json::json!(trimmed));
        }
    }

    let config = PluginConfig::new(config_values);
    state
        .save_plugin_config_use_case
        .execute(&id, enabled, config)
        .await?;

    let is_browser = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(|accept| accept.contains("text/html"))
        .unwrap_or(true);

    if is_browser {
        Ok(Redirect::to("/settings/plugins").into_response())
    } else {
        Ok(StatusCode::NO_CONTENT.into_response())
    }
}
