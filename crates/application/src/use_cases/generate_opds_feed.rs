use domain::{
    credited, secondary_contributors, BookFilter, BookFormat, BookPage, BookRepository,
    BookSortOrder, DomainError, DublinCoreTerm, OpdsEntry, OpdsFeed, OpdsLink, OpdsPaging,
    PageAnchor, PageRequest, Publication,
};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use std::sync::Arc;

const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub const OPDS_PAGE_SIZE: u32 = 50;

const ACQUISITION_FEED_TYPE: &str = "application/atom+xml;profile=opds-catalog;kind=acquisition";

pub enum OpdsFeedType {
    Root,
    AllBooks(PageRequest),
    Recent(PageRequest),
    Search(String, PageRequest),
}

fn page_href(base_href: &str, page: u32, anchor: Option<PageAnchor>) -> String {
    let separator = if base_href.contains('?') { '&' } else { '?' };
    match (page, anchor) {
        (1, _) => base_href.to_string(),
        (_, None) => format!("{base_href}{separator}page={page}"),
        (_, Some(PageAnchor::After(id))) => format!("{base_href}{separator}page={page}&after={id}"),
        (_, Some(PageAnchor::Before(id))) => {
            format!("{base_href}{separator}page={page}&before={id}")
        }
    }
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

fn dublin_core_of(publication: &Publication) -> Vec<(DublinCoreTerm, String)> {
    let languages = publication
        .languages
        .iter()
        .map(|language| (DublinCoreTerm::Language, language.tag().to_string()));
    let publisher = publication
        .publisher
        .iter()
        .map(|name| (DublinCoreTerm::Publisher, name.clone()));
    let issued = publication
        .published
        .iter()
        .map(|date| (DublinCoreTerm::Issued, date.as_str().to_string()));
    let isbn = publication
        .isbn()
        .map(|isbn| (DublinCoreTerm::Identifier, format!("urn:isbn:{isbn}")));
    languages
        .chain(publisher)
        .chain(issued)
        .chain(isbn)
        .collect()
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
            OpdsFeedType::AllBooks(page) => {
                let books = self
                    .book_repo
                    .search_page(&BookFilter::default(), BookSortOrder::TitleAsc, page)
                    .await?;
                self.build_acquisition_feed(
                    "urn:foxing:catalog:all",
                    labels.all_books,
                    "/opds/books",
                    books,
                    page,
                    labels,
                )?
            }
            OpdsFeedType::Recent(page) => {
                let books = self
                    .book_repo
                    .search_page(&BookFilter::default(), BookSortOrder::Recent, page)
                    .await?;
                self.build_acquisition_feed(
                    "urn:foxing:catalog:recent",
                    labels.recent,
                    "/opds/recent",
                    books,
                    page,
                    labels,
                )?
            }
            OpdsFeedType::Search(query, page) => {
                let books = self
                    .book_repo
                    .search_page(
                        &BookFilter::text(Some(&query)),
                        BookSortOrder::TitleAsc,
                        page,
                    )
                    .await?;
                let encoded_query = utf8_percent_encode(&query, QUERY_VALUE).to_string();
                self.build_acquisition_feed(
                    &format!("urn:foxing:catalog:search:{encoded_query}"),
                    &format!("{}{query}", labels.search_results_prefix),
                    &format!("/opds/search?q={encoded_query}"),
                    books,
                    page,
                    labels,
                )?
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
            authors: Vec::new(),
            contributors: Vec::new(),
            categories: Vec::new(),
            dublin_core: Vec::new(),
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
            authors: Vec::new(),
            contributors: Vec::new(),
            categories: Vec::new(),
            dublin_core: Vec::new(),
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
        base_href: &str,
        books: BookPage,
        request: PageRequest,
        labels: &OpdsFeedLabels,
    ) -> Result<OpdsFeed, DomainError> {
        let page_count = books.page_count();
        if books.page > page_count {
            return Err(DomainError::NotFound(format!(
                "Page {} is past the last page ({page_count})",
                books.page
            )));
        }
        let mut feed = OpdsFeed::new(id, title);
        feed.paging = Some(OpdsPaging {
            total_results: books.total,
            items_per_page: books.per_page,
            start_index: u64::from(books.page - 1) * u64::from(books.per_page) + 1,
        });

        let page_link = |rel: &str, page: u32, anchor: Option<PageAnchor>| OpdsLink {
            href: page_href(base_href, page, anchor),
            rel: rel.to_string(),
            mime_type: ACQUISITION_FEED_TYPE.to_string(),
            title: None,
        };
        feed.links
            .push(page_link("self", books.page, request.anchor()));
        feed.links.push(OpdsLink {
            href: "/opds".to_string(),
            rel: "start".to_string(),
            mime_type: "application/atom+xml;profile=opds-catalog;kind=navigation".to_string(),
            title: Some(labels.home.to_string()),
        });
        feed.links.push(page_link("first", 1, None));
        if books.page > 1 {
            let previous = books.page - 1;
            let anchor = books
                .items
                .first()
                .filter(|_| previous > 1)
                .map(|book| PageAnchor::Before(book.id));
            feed.links.push(page_link("previous", previous, anchor));
        }
        if let Some(last) = books.items.last().filter(|_| books.page < page_count) {
            feed.links.push(page_link(
                "next",
                books.page + 1,
                Some(PageAnchor::After(last.id)),
            ));
        }
        feed.links.push(page_link("last", page_count, None));

        for book in books.items {
            let mut links = Vec::new();

            if book.cover_path.is_some() {
                let cover_url = format!("/opds/covers/{}", book.id);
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
                    href: format!("/opds/books/{file_id}/download"),
                    rel: "http://opds-spec.org/acquisition".to_string(),
                    mime_type: mime.to_string(),
                    title: Some(format.to_string()),
                });
            }

            feed.entries.push(OpdsEntry {
                id: format!("urn:uuid:{}", book.id),
                title: book.title,
                updated: book.created_at,
                authors: credited(&book.contributors)
                    .map(|contributor| contributor.author.name.clone())
                    .collect(),
                contributors: secondary_contributors(&book.contributors)
                    .into_iter()
                    .map(|contributor| contributor.author.name.clone())
                    .collect(),
                categories: book.tags.into_iter().map(|tag| tag.name).collect(),
                dublin_core: dublin_core_of(&book.publication),
                summary: book.description,
                links,
            });
        }

        Ok(feed)
    }
}
