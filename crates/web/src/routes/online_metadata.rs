use crate::error::AppError;
use crate::extract::Checked;
use crate::i18n::Language;
use crate::state::AppState;
use application::SourceLookup;
use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::HeaderValue;
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::{Book, CoverReference, LanguageCode, MetadataQuery, MetadataSource};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct LookupParams {
    title: String,
    author: Option<String>,
}

#[derive(Serialize)]
pub struct LookupAnswer {
    sources: Vec<SourceLookup>,
}

pub async fn look_up_metadata(
    State(state): State<AppState>,
    lang: Language,
    Checked(Query(params)): Checked<Query<LookupParams>>,
) -> Result<Json<LookupAnswer>, AppError> {
    let mut query = MetadataQuery::new(&params.title, params.author.as_deref())?;
    if let Ok(language) = LanguageCode::parse(lang.as_str()) {
        query = query.preferring(language);
    }
    let sources = state.online_metadata_use_case.look_up(&query).await?;
    Ok(Json(LookupAnswer { sources }))
}

pub async fn preview_online_cover(
    State(state): State<AppState>,
    Checked(Path((source, reference))): Checked<Path<(MetadataSource, CoverReference)>>,
) -> Result<Response, AppError> {
    let cover = state
        .online_metadata_use_case
        .cover(source, &reference)
        .await?;
    let mime = HeaderValue::from_str(&cover.mime_type)
        .map_err(|error| domain::DomainError::Internal(format!("Cover type: {error}")))?;
    Ok((
        [
            (CONTENT_TYPE, mime),
            (
                CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=3600"),
            ),
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        ],
        cover.data,
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ChosenCover {
    source: MetadataSource,
    reference: CoverReference,
}

pub async fn apply_online_cover(
    State(state): State<AppState>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
    Checked(Json(chosen)): Checked<Json<ChosenCover>>,
) -> Result<Json<Book>, AppError> {
    let book = state
        .online_metadata_use_case
        .apply_cover(book_id, chosen.source, &chosen.reference)
        .await?;
    Ok(Json(book))
}
