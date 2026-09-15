use crate::components::{AppLayout, SettingsPage};
use crate::error::AppError;
use crate::routes::books::SearchQuery;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::response::Html;
use domain::{BookFormat, BookSortOrder};
use leptos::prelude::*;

pub async fn render_index_page(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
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
        />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}

pub async fn render_settings_page(
    State(state): State<AppState>,
) -> Result<Html<String>, AppError> {
    let plugins = state.list_plugins_use_case.execute().await?;
    let rendered_html = view! {
        <SettingsPage plugins=plugins />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}
