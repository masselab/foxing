use domain::{BookFormat, BookRepository, BookSortOrder, BookSummary, DomainError};
use std::sync::Arc;

pub struct SearchBooksUseCase {
    book_repo: Arc<dyn BookRepository>,
}

impl SearchBooksUseCase {
    pub fn new(book_repo: Arc<dyn BookRepository>) -> Self {
        Self { book_repo }
    }

    pub async fn execute(
        &self,
        query: Option<String>,
        format: Option<BookFormat>,
        sort: Option<BookSortOrder>,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let sort_order = sort.unwrap_or_default();
        self.book_repo
            .search_with_filter(query.as_deref(), format, sort_order)
            .await
    }
}
