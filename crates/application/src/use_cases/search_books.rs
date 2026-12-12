use domain::{
    BookFilter, BookPage, BookRepository, BookSortOrder, BookSummary, DomainError, PageRequest,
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
        filter: &BookFilter,
        sort: Option<BookSortOrder>,
    ) -> Result<Vec<BookSummary>, DomainError> {
        let sort = sort.unwrap_or_default();
        filter.ensure_sortable_by(sort)?;
        self.book_repo.search_with_filter(filter, sort).await
    }

    pub async fn execute_page(
        &self,
        filter: &BookFilter,
        sort: Option<BookSortOrder>,
        page: PageRequest,
    ) -> Result<BookPage, DomainError> {
        let sort = sort.unwrap_or_default();
        filter.ensure_sortable_by(sort)?;
        self.book_repo.search_page(filter, sort, page).await
    }

    pub async fn find_by_file_id(&self, file_id: Uuid) -> Result<BookSummary, DomainError> {
        self.book_repo
            .find_summary_by_file_id(file_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book for file '{file_id}' not found")))
    }
}
