use domain::{
    BookFormat, BookRepository, BookSortOrder, DomainError, OpdsEntry, OpdsFeed, OpdsLink,
};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use std::sync::Arc;

const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub enum OpdsFeedType {
    Root,
    AllBooks,
    Recent,
    Search(String),
}

pub struct OpdsFeedLabels {
    pub catalog_title: &'static str,
    pub all_books: &'static str,
    pub all_books_summary: &'static str,
    pub recent: &'static str,
    pub recent_summary: &'static str,
    pub search: &'static str,
    pub search_results_prefix: &'static str,
    pub home: &'static str,
}

pub struct GenerateOpdsFeedUseCase {
    book_repo: Arc<dyn BookRepository>,
}

impl GenerateOpdsFeedUseCase {
    pub fn new(book_repo: Arc<dyn BookRepository>) -> Self {
        Self { book_repo }
    }

    pub async fn execute(
        &self,
        feed_type: OpdsFeedType,
        labels: &OpdsFeedLabels,
    ) -> Result<String, DomainError> {
        let feed = match feed_type {
            OpdsFeedType::Root => self.build_root_feed(labels),
            OpdsFeedType::AllBooks => {
                let books = self
                    .book_repo
                    .search_with_filter(None, None, BookSortOrder::TitleAsc)
                    .await?;
                self.build_acquisition_feed(
                    "urn:foxing:catalog:all",
                    labels.all_books,
                    "/opds/books",
                    books,
                    labels,
                )
            }
            OpdsFeedType::Recent => {
                let books = self
                    .book_repo
                    .search_with_filter(None, None, BookSortOrder::Recent)
                    .await?;
                self.build_acquisition_feed(
                    "urn:foxing:catalog:recent",
                    labels.recent,
                    "/opds/recent",
                    books,
                    labels,
                )
            }
            OpdsFeedType::Search(query) => {
                let books = self
                    .book_repo
                    .search_with_filter(Some(&query), None, BookSortOrder::TitleAsc)
                    .await?;
                let encoded_query = utf8_percent_encode(&query, QUERY_VALUE).to_string();
                self.build_acquisition_feed(
                    &format!("urn:foxing:catalog:search:{encoded_query}"),
                    &format!("{}{query}", labels.search_results_prefix),
                    &format!("/opds/search?q={encoded_query}"),
                    books,
                    labels,
                )
            }
        };

        Ok(feed.to_xml())
    }

    fn build_root_feed(&self, labels: &OpdsFeedLabels) -> OpdsFeed {
        let mut feed = OpdsFeed::new("urn:foxing:root", labels.catalog_title);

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
            title: Some(labels.search.to_string()),
        });

        feed.entries.push(OpdsEntry {
            id: "urn:foxing:nav:all".to_string(),
            title: labels.all_books.to_string(),
            updated: feed.updated,
            author_name: None,
            summary: Some(labels.all_books_summary.to_string()),
            links: vec![OpdsLink {
                href: "/opds/books".to_string(),
                rel: "subsection".to_string(),
                mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
                title: Some(labels.all_books.to_string()),
            }],
        });

        feed.entries.push(OpdsEntry {
            id: "urn:foxing:nav:recent".to_string(),
            title: labels.recent.to_string(),
            updated: feed.updated,
            author_name: None,
            summary: Some(labels.recent_summary.to_string()),
            links: vec![OpdsLink {
                href: "/opds/recent".to_string(),
                rel: "subsection".to_string(),
                mime_type: "application/atom+xml;profile=opds-catalog;kind=acquisition".to_string(),
                title: Some(labels.recent.to_string()),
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
        labels: &OpdsFeedLabels,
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
            title: Some(labels.home.to_string()),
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
