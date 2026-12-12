use crate::error::AppError;
use crate::extract::Checked;
use crate::security::CurrentUser;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use domain::{Shelf, ShelfOwner, ShelfSummary, User};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct ShelfView {
    pub id: Uuid,
    pub name: String,
    pub shared: bool,
    pub manageable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holds_book: Option<bool>,
}

impl ShelfView {
    fn of(shelf: Shelf, viewer: &User) -> Self {
        Self {
            manageable: shelf.is_manageable_by(viewer),
            shared: shelf.owner == ShelfOwner::Shared,
            id: shelf.id,
            name: shelf.name,
            book_count: None,
            holds_book: None,
        }
    }

    fn counted(summary: ShelfSummary, viewer: &User) -> Self {
        Self {
            book_count: Some(summary.book_count),
            ..Self::of(summary.shelf, viewer)
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ShelfListQuery {
    pub book_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateShelfRequest {
    pub name: String,
    #[serde(default)]
    pub shared: bool,
}

#[derive(Debug, Deserialize)]
pub struct RenameShelfRequest {
    pub name: String,
}

pub async fn list_shelves(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Query(query)): Checked<Query<ShelfListQuery>>,
) -> Result<Json<Vec<ShelfView>>, AppError> {
    let viewer = current.signed_in()?;
    let shelves = state.manage_shelves_use_case;
    let views = match query.book_id {
        None => shelves
            .list(&viewer)
            .await?
            .into_iter()
            .map(|summary| ShelfView::counted(summary, &viewer))
            .collect(),
        Some(book_id) => {
            let listing = shelves.list_for_book(&viewer, book_id).await?;
            listing
                .shelves
                .into_iter()
                .map(|summary| {
                    let holds_book = listing.holding.contains(&summary.shelf.id);
                    ShelfView {
                        holds_book: Some(holds_book),
                        ..ShelfView::counted(summary, &viewer)
                    }
                })
                .collect()
        }
    };
    Ok(Json(views))
}

pub async fn create_shelf(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Json(request)): Checked<Json<CreateShelfRequest>>,
) -> Result<Response, AppError> {
    let actor = current.signed_in()?;
    let shelf = state
        .manage_shelves_use_case
        .create(&actor, &request.name, request.shared)
        .await?;
    Ok((StatusCode::CREATED, Json(ShelfView::of(shelf, &actor))).into_response())
}

pub async fn rename_shelf(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Json(request)): Checked<Json<RenameShelfRequest>>,
) -> Result<Json<ShelfView>, AppError> {
    let actor = current.signed_in()?;
    let shelf = state
        .manage_shelves_use_case
        .rename(&actor, id, &request.name)
        .await?;
    Ok(Json(ShelfView::of(shelf, &actor)))
}

pub async fn delete_shelf(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path(id)): Checked<Path<Uuid>>,
) -> Result<StatusCode, AppError> {
    let actor = current.signed_in()?;
    state.manage_shelves_use_case.delete(&actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_book_to_shelf(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path((id, book_id))): Checked<Path<(Uuid, Uuid)>>,
) -> Result<StatusCode, AppError> {
    let actor = current.signed_in()?;
    state
        .manage_shelves_use_case
        .add_book(&actor, id, book_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_book_from_shelf(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    Checked(Path((id, book_id))): Checked<Path<(Uuid, Uuid)>>,
) -> Result<StatusCode, AppError> {
    let actor = current.signed_in()?;
    state
        .manage_shelves_use_case
        .remove_book(&actor, id, book_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
