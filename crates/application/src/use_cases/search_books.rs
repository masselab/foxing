use domain::{BookRepository, BookSummary, DomainError};
use std::sync::Arc;

pub struct SearchBooksUseCase {
    book_repo: Arc<dyn BookRepository>,
}

impl SearchBooksUseCase {
    pub fn new(book_repo: Arc<dyn BookRepository>) -> Self {
        Self { book_repo }
    }

    pub async fn execute(&self, query: Option<String>) -> Result<Vec<BookSummary>, DomainError> {
        match query {
            Some(q) if !q.trim().is_empty() => self.book_repo.search(&q).await,
            _ => self.book_repo.list_summaries().await,
        }
    }
}
