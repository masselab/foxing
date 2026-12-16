use crate::components::hardcover_section::{HardcoverNotice, HardcoverPanel, HardcoverView};
use crate::components::users_page::ACCOUNT_PATH;
use crate::error::AppError;
use crate::hardcover_links::LinkState;
use crate::security::CurrentUser;
use crate::state::AppState;
use application::SyncHardcoverUseCase;
use axum::extract::State;
use axum::response::Redirect;
use axum::{Extension, Json};
use domain::{DomainError, User};
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Serialize)]
pub struct LinkStateView {
    pub state: &'static str,
}

fn sync_of(state: &AppState) -> Result<Arc<SyncHardcoverUseCase>, AppError> {
    state.hardcover_sync_use_case.clone().ok_or_else(|| {
        DomainError::NotFound("Hardcover sync is not set up on this server".to_string()).into()
    })
}

fn back_to_account(notice: Option<HardcoverNotice>) -> Redirect {
    match notice {
        Some(notice) => Redirect::to(&format!(
            "{ACCOUNT_PATH}?status={}#hardcover",
            notice.code()
        )),
        None => Redirect::to(&format!("{ACCOUNT_PATH}#hardcover")),
    }
}

pub async fn hardcover_view(
    state: &AppState,
    user: &User,
    status: Option<&str>,
) -> Result<Option<HardcoverView>, AppError> {
    let Some(sync) = state.hardcover_sync_use_case.as_ref() else {
        return Ok(None);
    };
    let panel = match state.hardcover_links.state(user.id) {
        Some(link) => HardcoverPanel::Linking(link),
        None => match sync.account(user).await? {
            Some(account) => HardcoverPanel::Connected(Box::new(account)),
            None => HardcoverPanel::Disconnected,
        },
    };
    Ok(Some(HardcoverView {
        panel,
        notice: status.and_then(HardcoverNotice::from_code),
    }))
}

pub async fn connect_hardcover(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
) -> Result<Redirect, AppError> {
    let user = current.signed_in()?;
    let sync = sync_of(&state)?;
    let authorization = sync.begin_link().await?;
    state.hardcover_links.track(sync, user.id, authorization);
    Ok(back_to_account(None))
}

pub async fn cancel_hardcover_link(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
) -> Result<Redirect, AppError> {
    let user = current.signed_in()?;
    sync_of(&state)?;
    state.hardcover_links.forget(user.id);
    Ok(back_to_account(None))
}

pub async fn sync_hardcover(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
) -> Result<Redirect, AppError> {
    let user = current.signed_in()?;
    let notice = match sync_of(&state)?.sync(&user).await {
        Ok(_) => HardcoverNotice::Synced,
        Err(DomainError::NotFound(message)) => return Err(DomainError::NotFound(message).into()),
        Err(error) => {
            tracing::warn!("Hardcover sync failed: {error}");
            HardcoverNotice::SyncFailed
        }
    };
    Ok(back_to_account(Some(notice)))
}

pub async fn disconnect_hardcover(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
) -> Result<Redirect, AppError> {
    let user = current.signed_in()?;
    let sync = sync_of(&state)?;
    state.hardcover_links.forget(user.id);
    sync.disconnect(&user).await?;
    Ok(back_to_account(Some(HardcoverNotice::Disconnected)))
}

pub async fn hardcover_link_state(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
) -> Result<Json<LinkStateView>, AppError> {
    let user = current.signed_in()?;
    let sync = sync_of(&state)?;
    let label = match state.hardcover_links.state(user.id) {
        Some(LinkState::Waiting { .. }) => "waiting",
        Some(LinkState::Failed(_)) => "failed",
        None if sync.account(&user).await?.is_some() => "connected",
        None => "none",
    };
    Ok(Json(LinkStateView { state: label }))
}
