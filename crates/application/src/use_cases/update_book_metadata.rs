use domain::{
    Book, BookRepository, Classification, ContributorList, ContributorName, DomainError,
    Identifier, LanguageCode, LibraryUnitOfWork, PartialDate, Publication, SeriesIndex,
    SeriesPlacement, TagList, ISBN_SCHEME,
};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Default)]
pub struct BookMetadataEdit {
    pub title: String,
    pub authors: String,
    pub description: Option<String>,
    pub series: Option<String>,
    pub series_index: Option<String>,
    pub tags: String,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub languages: String,
    pub isbn: Option<String>,
}

fn filled(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

impl BookMetadataEdit {
    fn publication(&self, current: &Publication) -> Result<Publication, DomainError> {
        let isbn = filled(self.isbn.as_deref())
            .map(|isbn| Identifier::new(ISBN_SCHEME, isbn))
            .transpose()?;
        let identifiers = isbn
            .into_iter()
            .chain(
                current
                    .identifiers
                    .iter()
                    .filter(|identifier| identifier.scheme != ISBN_SCHEME)
                    .cloned(),
            )
            .collect();
        Publication::new(
            filled(self.publisher.as_deref()),
            filled(self.published.as_deref())
                .map(PartialDate::parse)
                .transpose()?,
            self.languages
                .split(',')
                .filter(|code| !code.trim().is_empty())
                .map(LanguageCode::parse)
                .collect::<Result<_, _>>()?,
            identifiers,
        )
    }

    fn classification(&self) -> Result<Classification, DomainError> {
        let series = self
            .series
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(|name| {
                let index = match self.series_index.as_deref().map(str::trim) {
                    Some(raw) if !raw.is_empty() => SeriesIndex::parse(raw)?,
                    _ => SeriesIndex::new(1.0)?,
                };
                SeriesPlacement::new(name, index)
            })
            .transpose()?;
        Ok(Classification {
            series,
            tags: TagList::from_comma_list(&self.tags)?,
        })
    }
}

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
        edit: BookMetadataEdit,
    ) -> Result<Book, DomainError> {
        let mut book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;

        let classification = edit.classification()?;
        book.publication = edit.publication(&book.publication)?;
        let still_uncredited = book.contributors.is_empty() && edit.authors.trim().is_empty();
        let requested = if still_uncredited {
            ContributorList::new(Vec::new())?
        } else {
            ContributorList::authors_from_byline(&edit.authors)?
        };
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
        book.update_metadata(edit.title, edit.description)?;

        self.catalog
            .revise_book(book, contributors, classification)
            .await
    }
}
