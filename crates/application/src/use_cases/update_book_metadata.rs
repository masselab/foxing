use domain::{AuthorRepository, Book, BookRepository, DomainError};
use std::sync::Arc;
use uuid::Uuid;

pub struct UpdateBookMetadataUseCase {
    author_repo: Arc<dyn AuthorRepository>,
    book_repo: Arc<dyn BookRepository>,
}

impl UpdateBookMetadataUseCase {
    pub fn new(
        author_repo: Arc<dyn AuthorRepository>,
        book_repo: Arc<dyn BookRepository>,
    ) -> Self {
        Self {
            author_repo,
            book_repo,
        }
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

        let author = self.author_repo.get_or_create(&author_name).await?;

        let cleaned_description = description
            .map(|d| domain::clean_html_description(&d))
            .filter(|d| !d.is_empty());

        book.update_metadata(title, author.id, cleaned_description)?;
        self.book_repo.update(&book).await?;

        Ok(book)
    }
}
