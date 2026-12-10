use domain::{
    BookFormat, BookPage, BookRepository, BookSortOrder, BookSummary, DomainError, PageRequest,
};
use std::sync::Arc;
use uuid::Uuid;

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

    pub async fn execute_page(
        &self,
        query: Option<String>,
        format: Option<BookFormat>,
        sort: Option<BookSortOrder>,
        page: PageRequest,
    ) -> Result<BookPage, DomainError> {
        self.book_repo
            .search_page(query.as_deref(), format, sort.unwrap_or_default(), page)
            .await
    }

    pub async fn find_by_file_id(&self, file_id: Uuid) -> Result<BookSummary, DomainError> {
        self.book_repo
            .find_summary_by_file_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book for file '{file_id}' not found")))
    }
}
