use crate::components::AppLayout;
use crate::error::AppError;
use crate::routes::books::SearchQuery;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::response::Html;
use leptos::prelude::*;

pub async fn render_index_page(
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> Result<Html<String>, AppError> {
    let query_param = params.q.clone();
    let books = state.search_books_use_case.execute(params.q).await?;
    let rendered_html = view! {
        <AppLayout books=books query=query_param />
    }
    .to_html();
    let html = format!("<!DOCTYPE html>\n{rendered_html}");

    Ok(Html(html))
}
