pub mod books;
pub mod page;

use crate::state::AppState;
use axum::routing::{get, post};
use axum::Router;

pub fn app_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(page::render_index_page))
        .route("/api/books", get(books::list_or_search_books))
        .route("/api/books/upload", post(books::upload_book))
        .route("/api/books/:file_id/download", get(books::download_book_file))
        .route("/api/covers/:book_id", get(books::get_book_cover))
        .with_state(state)
}
