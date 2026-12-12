use domain::{
    Book, BookRepository, ContributorList, ContributorName, DomainError, LibraryUnitOfWork,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct UpdateBookMetadataUseCase {
    catalog: Arc<dyn LibraryUnitOfWork>,
    book_repo: Arc<dyn BookRepository>,
}

fn current_contributors(book: &Book) -> Result<ContributorList, DomainError> {
    ContributorList::new(
        book.contributors
            .iter()
            .map(|contributor| ContributorName {
                name: contributor.author.name.clone(),
                sort_name: Some(contributor.author.sort_name.clone()),
                role: contributor.role,
            })
            .collect(),
    )
}

impl UpdateBookMetadataUseCase {
    pub fn new(catalog: Arc<dyn LibraryUnitOfWork>, book_repo: Arc<dyn BookRepository>) -> Self {
        Self { catalog, book_repo }
    }

    pub async fn execute(
        &self,
        book_id: Uuid,
        title: String,
        authors: String,
        description: Option<String>,
    ) -> Result<Book, DomainError> {
        let mut book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;

        let requested = ContributorList::authors_from_byline(&authors)?;
        let unchanged = requested
            .items()
            .iter()
            .map(|contributor| contributor.name.as_str())
            .eq(domain::credited(&book.contributors).map(|c| c.author.name.as_str()));
        let contributors = if unchanged {
            current_contributors(&book)?
        } else {
            requested.replacing_credited(&book.contributors)?
        };
        book.update_metadata(title, description)?;

        self.catalog.revise_book(book, contributors).await
    }
}
