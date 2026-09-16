use crate::components::{AppLayout, SettingsPage};
use crate::error::AppError;
use crate::i18n::Language;
use crate::routes::books::SearchQuery;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::response::Html;
use domain::{BookFormat, BookSortOrder};
use leptos::prelude::*;

pub async fn render_index_page(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let query_param = params.q.clone();
    let format_param = params.format.clone();
    let sort_param = params.sort.clone();

    let format_filter = match &params.format {
        Some(f) if !f.trim().is_empty() && f != "all" => Some(BookFormat::from_extension(f)?),
        _ => None,
    };
    let sort_order = match &params.sort {
        Some(s) if !s.trim().is_empty() => Some(BookSortOrder::from_str_opt(s)?),
        _ => None,
    };

    let books = state
        .search_books_use_case
        .execute(params.q, format_filter, sort_order)
        .await?;

    let rendered_html = view! {
        <AppLayout
            books=books
            query=query_param
            current_format=format_param
            current_sort=sort_param
            lang=lang
        />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}

#[derive(serde::Deserialize, Default)]
pub struct SettingsPageQuery {
    pub status: Option<String>,
}

pub async fn render_settings_page(
    State(state): State<AppState>,
    Query(query): Query<SettingsPageQuery>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let plugins = state.list_plugins_use_case.execute().await?;
    let rendered_html = view! {
        <SettingsPage plugins=plugins lang=lang status=query.status />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}

pub async fn render_reader_page(
    State(state): State<AppState>,
    axum::extract::Path(file_id): axum::extract::Path<uuid::Uuid>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let book_file = state
        .file_repo
        .get_by_id(file_id)
        .await?
        .ok_or_else(|| domain::DomainError::NotFound(format!("File '{file_id}' not found")))?;

    let summary = state
        .search_books_use_case
        .execute(None, None, None)
        .await?
        .into_iter()
        .find(|s| s.file_ids.contains(&file_id))
        .ok_or_else(|| domain::DomainError::NotFound(format!("Book for file '{file_id}' not found")))?;

    let initial_chapter = if book_file.format == BookFormat::Epub {
        state.read_book_chapter_use_case.execute(file_id, 0).await.ok()
    } else {
        None
    };

    let rendered_html = view! {
        <crate::components::ReaderPage
            book=summary
            file=book_file
            initial_chapter=initial_chapter
            lang=lang
        />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}
