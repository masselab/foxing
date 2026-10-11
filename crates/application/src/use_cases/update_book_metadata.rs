use domain::{Author, Book, BookRepository, DomainError, LibraryUnitOfWork};
use std::sync::Arc;
use uuid::Uuid;

pub struct UpdateBookMetadataUseCase {
    catalog: Arc<dyn LibraryUnitOfWork>,
    book_repo: Arc<dyn BookRepository>,
}

impl UpdateBookMetadataUseCase {
    pub fn new(catalog: Arc<dyn LibraryUnitOfWork>, book_repo: Arc<dyn BookRepository>) -> Self {
        Self { catalog, book_repo }
    }

    pub async fn execute(
        &self,
        book_id: Uuid,
        title: String,
        author_name: String,
        description: Option<String>,
    ) -> Result<Book, DomainError> {
        let mut book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;

        let author = Author::new(&author_name)?;
        let current_author_id = book.author_id;
        book.update_metadata(title, current_author_id, description)?;

        self.catalog.revise_book(book, &author.name).await
    }
}
