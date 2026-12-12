mod support;

use std::collections::HashSet;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use domain::{Book, BookFile, BookFormat};
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;
use xml::reader::{EventReader, XmlEvent};

const OPDS_CLIENT_ACCEPT: &str = "application/atom+xml;profile=opds-catalog;kind=acquisition, application/atom+xml;q=0.9, application/xml;q=0.8, */*;q=0.5";
const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7";
const FEED_PAGE_SIZE: usize = 50;
const PAGED_BOOKS: usize = 120;
const OTHER_BOOKS: usize = 3;

struct Fetched {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

async fn fetch(app: &TestApp, uri: &str, accept: &str) -> Fetched {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header("Accept", accept)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    Fetched {
        status,
        headers,
        body,
    }
}

async fn seeded_library() -> TestApp {
    let app = TestApp::builder().file_database().build().await;
    let author = app
        .author_repo
        .get_or_create("Paging Author")
        .await
        .unwrap();
    let titles = (0..PAGED_BOOKS)
        .map(|index| format!("Paged Book {index:03}"))
        .chain((0..OTHER_BOOKS).map(|index| format!("Outlier {index}")));
    for (index, title) in titles.enumerate() {
        let book = Book::new(
            title,
            vec![domain::Contributor::author(author.clone())],
            None,
            None,
        )
        .unwrap();
        app.state.book_repo.insert(&book).await.unwrap();
        let file = BookFile::new(
            book.id,
            BookFormat::Epub,
            format!("books/{index}.epub"),
            1024,
        )
        .unwrap();
        support::store_book_file(&app, &file).await;
    }
    app
}

struct FeedPage {
    entry_ids: Vec<String>,
    links: Vec<(String, String)>,
    total_results: Option<u64>,
    items_per_page: Option<u64>,
    start_index: Option<u64>,
}

impl FeedPage {
    fn link(&self, rel: &str) -> Option<String> {
        self.links
            .iter()
            .find(|(link_rel, _)| link_rel == rel)
            .map(|(_, href)| href.clone())
    }
}

fn parse_feed(xml: &str) -> FeedPage {
    let events = EventReader::from_str(xml)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|error| panic!("feed is not well-formed XML: {error}\n{xml}"));
    assert!(matches!(events.last(), Some(XmlEvent::EndDocument)));
    let mut page = FeedPage {
        entry_ids: Vec::new(),
        links: Vec::new(),
        total_results: None,
        items_per_page: None,
        start_index: None,
    };
    let mut path: Vec<String> = Vec::new();
    for event in events {
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                let attribute = |wanted: &str| {
                    attributes
                        .iter()
                        .find(|attribute| attribute.name.local_name == wanted)
                        .map(|attribute| attribute.value.clone())
                };
                if name.local_name == "link" && path.len() == 1 {
                    page.links
                        .push((attribute("rel").unwrap(), attribute("href").unwrap()));
                }
                let qualified = match name.namespace.as_deref() {
                    Some("http://a9.com/-/spec/opensearch/1.1/") => {
                        format!("opensearch:{}", name.local_name)
                    }
                    _ => name.local_name,
                };
                path.push(qualified);
            }
            XmlEvent::EndElement { .. } => {
                path.pop();
            }
            XmlEvent::Characters(text) => {
                let parent = path.iter().map(String::as_str).collect::<Vec<_>>();
                match parent.as_slice() {
                    ["feed", "entry", "id"] => page.entry_ids.push(text),
                    ["feed", "opensearch:totalResults"] => page.total_results = text.parse().ok(),
                    ["feed", "opensearch:itemsPerPage"] => page.items_per_page = text.parse().ok(),
                    ["feed", "opensearch:startIndex"] => page.start_index = text.parse().ok(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    page
}

async fn walk_feed(app: &TestApp, first_uri: &str, expected_total: usize) {
    let mut uri = first_uri.to_string();
    let mut seen = HashSet::new();
    let mut pages: Vec<Vec<String>> = Vec::new();
    let mut first_href = None;
    let mut last_href = None;
    let expected_pages = expected_total.div_ceil(FEED_PAGE_SIZE);
    for page_number in 1..=expected_pages {
        let fetched = fetch(app, &uri, OPDS_CLIENT_ACCEPT).await;
        assert_eq!(fetched.status, StatusCode::OK, "{uri}");
        let page = parse_feed(&fetched.body);
        let expected_entries =
            FEED_PAGE_SIZE.min(expected_total - (page_number - 1) * FEED_PAGE_SIZE);
        assert_eq!(page.entry_ids.len(), expected_entries, "{uri}");
        assert_eq!(page.total_results, Some(expected_total as u64), "{uri}");
        assert_eq!(page.items_per_page, Some(FEED_PAGE_SIZE as u64), "{uri}");
        assert_eq!(
            page.start_index,
            Some(((page_number - 1) * FEED_PAGE_SIZE + 1) as u64),
            "{uri}"
        );
        for id in &page.entry_ids {
            assert!(seen.insert(id.clone()), "{id} appears on two pages");
        }
        let self_href = page.link("self").expect("self link");
        let first = page.link("first").expect("first link");
        let last = page.link("last").expect("last link");
        assert_eq!(*first_href.get_or_insert(first.clone()), first);
        assert_eq!(*last_href.get_or_insert(last.clone()), last);
        if page_number == 1 {
            assert_eq!(first, self_href);
            assert_eq!(page.link("previous"), None);
        } else {
            let previous = page.link("previous").expect("previous link");
            assert_eq!(
                entries_at(app, &previous).await,
                *pages.last().unwrap(),
                "{uri} -> {previous}"
            );
        }
        pages.push(page.entry_ids.clone());
        match page.link("next") {
            Some(next) => {
                assert!(
                    page_number < expected_pages,
                    "{uri} has a next link on its last page"
                );
                uri = next;
            }
            None => {
                assert_eq!(
                    page_number, expected_pages,
                    "{uri} stops before the last page"
                );
                assert_eq!(entries_at(app, &last).await, page.entry_ids, "{last}");
            }
        }
    }
    assert_eq!(seen.len(), expected_total);
}

async fn entries_at(app: &TestApp, uri: &str) -> Vec<String> {
    let fetched = fetch(app, uri, OPDS_CLIENT_ACCEPT).await;
    assert_eq!(fetched.status, StatusCode::OK, "{uri}");
    parse_feed(&fetched.body).entry_ids
}

#[tokio::test]
async fn all_books_feed_pages_with_next_previous_first_and_last_links() {
    let app = seeded_library().await;
    walk_feed(&app, "/opds/books", PAGED_BOOKS + OTHER_BOOKS).await;
}

#[tokio::test]
async fn recent_feed_pages_the_same_way() {
    let app = seeded_library().await;
    walk_feed(&app, "/opds/recent", PAGED_BOOKS + OTHER_BOOKS).await;
}

#[tokio::test]
async fn search_feed_pages_and_keeps_the_query_in_its_links() {
    let app = seeded_library().await;
    walk_feed(&app, "/opds/search?q=Paged%20Book", PAGED_BOOKS).await;
    let page = parse_feed(
        &fetch(&app, "/opds/search?q=Paged%20Book", OPDS_CLIENT_ACCEPT)
            .await
            .body,
    );
    let next = page.link("next").unwrap();
    assert!(
        next.starts_with("/opds/search?q=Paged%20Book&page=2&after="),
        "{next}"
    );
}

#[tokio::test]
async fn small_library_feed_has_no_next_or_previous_link() {
    let app = TestApp::builder().file_database().build().await;
    let page = parse_feed(&fetch(&app, "/opds/books", OPDS_CLIENT_ACCEPT).await.body);
    assert!(page.entry_ids.is_empty());
    assert_eq!(page.total_results, Some(0));
    assert_eq!(page.link("next"), None);
    assert_eq!(page.link("previous"), None);
    assert_eq!(page.link("first").as_deref(), Some("/opds/books"));
    assert_eq!(page.link("last").as_deref(), Some("/opds/books"));
}

#[tokio::test]
async fn invalid_or_past_the_end_pages_are_rejected() {
    let app = seeded_library().await;
    assert_eq!(
        fetch(&app, "/opds/books?page=0", OPDS_CLIENT_ACCEPT)
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fetch(&app, "/opds/books?page=two", OPDS_CLIENT_ACCEPT)
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fetch(&app, "/opds/recent?page=4", OPDS_CLIENT_ACCEPT)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fetch(&app, "/opds/search?q=Paged&page=4", OPDS_CLIENT_ACCEPT)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn every_opds_response_varies_on_accept_and_is_privately_cacheable() {
    let app = seeded_library().await;
    for (uri, accept) in [
        ("/opds", OPDS_CLIENT_ACCEPT),
        ("/opds", CHROME_ACCEPT),
        ("/opds/books", OPDS_CLIENT_ACCEPT),
        ("/opds/books?page=2", OPDS_CLIENT_ACCEPT),
        ("/opds/recent", OPDS_CLIENT_ACCEPT),
        ("/opds/search?q=Paged", OPDS_CLIENT_ACCEPT),
        ("/opds/portal", CHROME_ACCEPT),
        ("/kindle", CHROME_ACCEPT),
    ] {
        let fetched = fetch(&app, uri, accept).await;
        assert_eq!(fetched.status, StatusCode::OK, "{uri}");
        let vary = fetched
            .headers
            .get("vary")
            .map(|value| value.to_str().unwrap().to_ascii_lowercase());
        let vary_fields = vary
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>();
        for field in ["accept", "accept-language", "cookie"] {
            assert!(
                vary_fields.contains(&field),
                "{uri} with {accept}: Vary {vary:?} lacks {field}"
            );
        }
        let cache_control = fetched
            .headers
            .get("cache-control")
            .map(|value| value.to_str().unwrap().to_string())
            .unwrap_or_default();
        assert!(
            cache_control.contains("private"),
            "{uri}: Cache-Control {cache_control:?}"
        );
        assert!(
            cache_control.contains("max-age="),
            "{uri}: Cache-Control {cache_control:?}"
        );
    }
}

#[tokio::test]
async fn browser_portal_lists_one_page_of_books_with_pager_links() {
    let app = seeded_library().await;
    for base in ["/kindle", "/opds/portal", "/opds"] {
        let first = fetch(&app, base, CHROME_ACCEPT).await;
        assert_eq!(first.status, StatusCode::OK, "{base}");
        assert!(
            first.body.contains("kindle-addr-display"),
            "{base} is not the portal"
        );
        assert_eq!(
            first.body.matches("class=\"kindle-book-row\"").count(),
            FEED_PAGE_SIZE,
            "{base}"
        );
        assert!(
            first
                .body
                .contains(&format!("rel=\"next\" href=\"{base}?page=2&amp;after=")),
            "{base}"
        );
        assert!(!first.body.contains("rel=\"prev\""), "{base}");

        let last = fetch(&app, &format!("{base}?page=3"), CHROME_ACCEPT).await;
        assert_eq!(last.status, StatusCode::OK, "{base}");
        assert_eq!(
            last.body.matches("class=\"kindle-book-row\"").count(),
            PAGED_BOOKS + OTHER_BOOKS - 2 * FEED_PAGE_SIZE,
            "{base}"
        );
        assert!(
            last.body
                .contains(&format!("rel=\"prev\" href=\"{base}?page=2&amp;before=")),
            "{base}"
        );
        assert!(!last.body.contains("rel=\"next\""), "{base}");
    }
}
