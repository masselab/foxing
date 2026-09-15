use domain::{
    BookFormat, BookRepository, BookSortOrder, DomainError, OpdsEntry, OpdsFeed, OpdsLink,
};
use std::sync::Arc;

pub enum OpdsFeedType {
    Root,
    AllBooks,
    Recent,
    Search(String),
}

pub struct GenerateOpdsFeedUseCase {
    book_repo: Arc<dyn BookRepository>,
}

impl GenerateOpdsFeedUseCase {
    pub fn new(book_repo: Arc<dyn BookRepository>) -> Self {
        Self { book_repo }
    }

    pub async fn execute(&self, feed_type: OpdsFeedType) -> Result<String, DomainError> {
        let feed = match feed_type {
            OpdsFeedType::Root => self.build_root_feed(),
            OpdsFeedType::AllBooks => {
                let books = self
                    .book_repo
                    .search_with_filter(None, None, BookSortOrder::TitleAsc)
                    .await?;
                self.build_acquisition_feed(
                    "urn:calibre:catalog:all",
                    "Tous les livres",
                    "/opds/books",
                    books,
                )
            }
            OpdsFeedType::Recent => {
                let books = self
                    .book_repo
                    .search_with_filter(None, None, BookSortOrder::Recent)
                    .await?;
                self.build_acquisition_feed(
                    "urn:calibre:catalog:recent",
                    "Récemment ajoutés",
                    "/opds/recent",
                    books,
                )
            }
            OpdsFeedType::Search(query) => {
                let books = self
                    .book_repo
                    .search_with_filter(Some(&query), None, BookSortOrder::TitleAsc)
                    .await?;
                self.build_acquisition_feed(
                    &format!("urn:calibre:catalog:search:{query}"),
                    &format!("Recherche : {query}"),
                    &format!("/opds/search?q={query}"),
                    books,
                )
            }
        };

        Ok(feed.to_xml())
    }

    fn build_root_feed(&self) -> OpdsFeed {
        let mut feed = OpdsFeed::new("urn:calibre:root", "Bibliothèque Calibre");

        feed.links.push(OpdsLink {
            href: "/opds".to_string(),
            rel: "self".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=navigation".to_string(),
            title: None,
        });
        feed.links.push(OpdsLink {
            href: "/opds".to_string(),
            rel: "start".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=navigation".to_string(),
            title: None,
        });
        feed.links.push(OpdsLink {
            href: "/opds/search?q={searchTerms}".to_string(),
            rel: "search".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
            title: Some("Recherche dans le catalogue".to_string()),
        });

        feed.entries.push(OpdsEntry {
            id: "urn:calibre:nav:all".to_string(),
            title: "Tous les livres".to_string(),
            updated: feed.updated,
            author_name: None,
            summary: Some("Parcourir tous les livres du catalogue".to_string()),
            links: vec![OpdsLink {
                href: "/opds/books".to_string(),
                rel: "subsection".to_string(),
                mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
                title: Some("Tous les livres".to_string()),
            }],
        });

        feed.entries.push(OpdsEntry {
            id: "urn:calibre:nav:recent".to_string(),
            title: "Récemment ajoutés".to_string(),
            updated: feed.updated,
            author_name: None,
            summary: Some("Les derniers livres ajoutés à la bibliothèque".to_string()),
            links: vec![OpdsLink {
                href: "/opds/recent".to_string(),
                rel: "subsection".to_string(),
                mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
                title: Some("Récemment ajoutés".to_string()),
            }],
        });

        feed
    }

    fn build_acquisition_feed(
        &self,
        id: &str,
        title: &str,
        self_href: &str,
        books: Vec<domain::BookSummary>,
    ) -> OpdsFeed {
        let mut feed = OpdsFeed::new(id, title);

        feed.links.push(OpdsLink {
            href: self_href.to_string(),
            rel: "self".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
            title: None,
        });
        feed.links.push(OpdsLink {
            href: "/opds".to_string(),
            rel: "start".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=navigation".to_string(),
            title: Some("Accueil".to_string()),
        });

        for book in books {
            let mut links = Vec::new();

            if book.cover_path.is_some() {
                let cover_url = format!("/api/covers/{}", book.id);
                links.push(OpdsLink {
                    href: cover_url.clone(),
                    rel: "http://opds-spec.org/image".to_string(),
                    mime_type: "image/jpeg".to_string(),
                    title: None,
                });
                links.push(OpdsLink {
                    href: cover_url,
                    rel: "http://opds-spec.org/image/thumbnail".to_string(),
                    mime_type: "image/jpeg".to_string(),
                    title: None,
                });
            }

            for (file_id, format) in book.file_ids.iter().zip(book.formats.iter()) {
                let mime = match format {
                    BookFormat::Epub => "application/epub+zip",
                    BookFormat::Pdf => "application/pdf",
                };
                links.push(OpdsLink {
                    href: format!("/api/books/{file_id}/download"),
                    rel: "http://opds-spec.org/acquisition".to_string(),
                    mime_type: mime.to_string(),
                    title: Some(format.to_string()),
                });
            }

            feed.entries.push(OpdsEntry {
                id: format!("urn:uuid:{}", book.id),
                title: book.title,
                updated: book.created_at,
                author_name: Some(book.author_name),
                summary: book.description,
                links,
            });
        }

        feed
    }
}
