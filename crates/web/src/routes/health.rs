use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;

pub async fn healthz(State(state): State<AppState>) -> Result<Json<serde_json::Value>, AppError> {
    state.user_repo.count().await?;
    Ok(Json(
        serde_json::json!({ "status": "ok", "database": "ok" }),
    ))
}
