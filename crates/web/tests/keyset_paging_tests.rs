mod support;

use std::collections::HashSet;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::{BookFile, BookFormat};
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;
use uuid::Uuid;

const CHROME_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8";
const OPDS_CLIENT_ACCEPT: &str = "application/atom+xml;profile=opds-catalog;kind=acquisition, application/atom+xml;q=0.9, */*;q=0.5";
const PER_PAGE: usize = 5;
const OPDS_PAGE: usize = 50;
const SORTS: [&str; 4] = ["recent", "title_asc", "title_desc", "author_asc"];

struct Fetched {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

async fn fetch(app: &TestApp, uri: &str, accept: &str) -> Fetched {
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri(uri).header(header::ACCEPT, accept).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
    let body = String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    Fetched { status, location, body }
}

async fn insert_author(app: &TestApp, name: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO authors (id, name) VALUES (?, ?)")
        .bind(id.to_string())
        .bind(name)
        .execute(&app.pool)
        .await
        .unwrap();
    id
}

async fn library_with_ties(book_count: usize) -> TestApp {
    let app = TestApp::builder().file_database().build().await;
    let mut authors = Vec::new();
    for name in ["Ada Writer", "ada writer", "Zed Novelist"] {
        authors.push(insert_author(&app, name).await);
    }
    for index in 0..book_count {
        let id = Uuid::new_v4();
        let title = match index % 4 {
            0 => "Twin Title".to_string(),
            1 => "twin title".to_string(),
            _ => format!("Volume {index:03}"),
        };
        sqlx::query("INSERT INTO books (id, title, author_id, created_at) VALUES (?, ?, ?, ?)")
            .bind(id.to_string())
            .bind(title)
            .bind(authors[index % authors.len()].to_string())
            .bind(format!("2026-02-0{}T08:00:00+00:00", 1 + index % 2))
            .execute(&app.pool)
            .await
            .unwrap();
        let format = if index % 3 == 0 { BookFormat::Pdf } else { BookFormat::Epub };
        let file = BookFile::new(id, format, format!("books/{index}.{}", format.extension()), 1024).unwrap();
        support::store_book_file(&app, &file).await;
    }
    app
}

fn book_ids(html: &str) -> Vec<String> {
    html.split("<article data-book-id=\"")
        .skip(1)
        .map(|rest| rest[..36].to_string())
        .collect()
}

fn pager_link(html: &str, rel: &str) -> Option<String> {
    let marker = format!("rel=\"{rel}\" href=\"");
    let start = html.find(&marker)? + marker.len();
    let end = start + html[start..].find('"')?;
    Some(html[start..end].replace("&amp;", "&"))
}

fn assert_once_each(walked: &[String], expected: &HashSet<String>, context: &str) {
    let distinct: HashSet<String> = walked.iter().cloned().collect();
    assert_eq!(distinct.len(), walked.len(), "duplicate entries while {context}");
    assert_eq!(&distinct, expected, "missing entries while {context}");
}

async fn walk_catalog(app: &TestApp, first: &str) -> (Vec<String>, Vec<String>) {
    let mut uri = first.to_string();
    let mut forward = Vec::new();
    let mut pages = Vec::new();
    loop {
        let fetched = fetch(app, &uri, CHROME_ACCEPT).await;
        assert_eq!(fetched.status, StatusCode::OK, "{uri}");
        let ids = book_ids(&fetched.body);
        assert!(!ids.is_empty(), "{uri} lists no book");
        forward.extend(ids.clone());
        pages.push((uri.clone(), fetched.body.clone(), ids));
        match pager_link(&fetched.body, "next") {
            Some(next) => uri = next,
            None => break,
        }
    }
    let mut backward = pages.last().unwrap().2.clone();
    let mut body = pages.last().unwrap().1.clone();
    while let Some(previous) = pager_link(&body, "prev") {
        let fetched = fetch(app, &previous, CHROME_ACCEPT).await;
        assert_eq!(fetched.status, StatusCode::OK, "{previous}");
        let mut ids = book_ids(&fetched.body);
        ids.extend(backward);
        backward = ids;
        body = fetched.body;
    }
    (forward, backward)
}

#[tokio::test]
async fn catalog_pager_walks_every_book_once_under_every_sort_filter_and_search() {
    let app = library_with_ties(35).await;
    let all: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT b.id, b.title, a.name FROM books b JOIN authors a ON a.id = b.author_id",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    let pdf: HashSet<String> = sqlx::query_scalar("SELECT book_id FROM book_files WHERE format = 'pdf'")
        .fetch_all(&app.pool)
        .await
        .unwrap()
        .into_iter()
        .collect();
    for sort in SORTS {
        for (filter, expected) in [
            ("", all.iter().map(|(id, _, _)| id.clone()).collect::<HashSet<_>>()),
            ("&format=pdf", pdf.clone()),
            (
                "&q=twin",
                all.iter().filter(|(_, title, _)| title.to_lowercase().contains("twin")).map(|(id, _, _)| id.clone()).collect(),
            ),
            (
                "&q=writer",
                all.iter().filter(|(_, _, author)| author.to_lowercase().contains("writer")).map(|(id, _, _)| id.clone()).collect(),
            ),
        ] {
            assert!(expected.len() > 2 * PER_PAGE, "{filter} must span several pages");
            let first = format!("/?sort={sort}{filter}&per_page={PER_PAGE}");
            let (forward, backward) = walk_catalog(&app, &first).await;
            assert_once_each(&forward, &expected, &format!("following next links from {first}"));
            assert_eq!(backward, forward, "previous links from the last page of {first} must retrace the walk");

            let mut numbered = Vec::new();
            for number in 1..=expected.len().div_ceil(PER_PAGE) {
                let fetched = fetch(&app, &format!("{first}&page={number}"), CHROME_ACCEPT).await;
                assert_eq!(fetched.status, StatusCode::OK);
                numbered.extend(book_ids(&fetched.body));
            }
            assert_eq!(numbered, forward, "numbered pages of {first} must match the anchored walk");
        }
    }
}

fn feed_entries(xml: &str) -> Vec<String> {
    xml.split("<id>urn:uuid:").skip(1).map(|rest| rest[..36].to_string()).collect()
}

fn feed_link(xml: &str, rel: &str) -> Option<String> {
    let start = xml.find(&format!("rel=\"{rel}\""))?;
    let tag_start = xml[..start].rfind("<link")?;
    let tag = &xml[tag_start..tag_start + xml[tag_start..].find("/>")?];
    let href_start = tag.find("href=\"")? + 6;
    let href = &tag[href_start..];
    Some(href[..href.find('"')?].replace("&amp;", "&"))
}

#[tokio::test]
async fn opds_feeds_walk_every_book_once_across_ties_in_both_directions() {
    let app = library_with_ties(2 * OPDS_PAGE + 17).await;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM books").fetch_one(&app.pool).await.unwrap();
    for (first, expected_total) in [("/opds/books", total as usize), ("/opds/recent", total as usize)] {
        let mut uri = first.to_string();
        let mut forward = Vec::new();
        let last_body = loop {
            let fetched = fetch(&app, &uri, OPDS_CLIENT_ACCEPT).await;
            assert_eq!(fetched.status, StatusCode::OK, "{uri}");
            forward.extend(feed_entries(&fetched.body));
            match feed_link(&fetched.body, "next") {
                Some(next) => uri = next,
                None => break fetched.body,
            }
        };
        let distinct: HashSet<&String> = forward.iter().collect();
        assert_eq!(distinct.len(), forward.len(), "duplicate entries in {first}");
        assert_eq!(forward.len(), expected_total, "missing entries in {first}");

        let last = feed_link(&last_body, "last").unwrap();
        let mut backward = feed_entries(&fetch(&app, &last, OPDS_CLIENT_ACCEPT).await.body);
        let mut body = fetch(&app, &last, OPDS_CLIENT_ACCEPT).await.body;
        while let Some(previous) = feed_link(&body, "previous") {
            body = fetch(&app, &previous, OPDS_CLIENT_ACCEPT).await.body;
            let mut entries = feed_entries(&body);
            entries.extend(backward);
            backward = entries;
        }
        assert_eq!(backward, forward, "previous links from {last} must retrace {first}");
    }
}

#[tokio::test]
async fn a_page_anchored_on_a_deleted_book_redirects_to_the_numbered_page() {
    let app = library_with_ties(12).await;
    let gone = Uuid::new_v4();
    for (uri, accept, target) in [
        (format!("/?sort=title_asc&page=2&after={gone}&per_page=5"), CHROME_ACCEPT, "/?sort=title_asc&page=2&per_page=5"),
        (format!("/fragments/books?page=2&before={gone}"), CHROME_ACCEPT, "/fragments/books?page=2"),
        (format!("/opds/books?page=2&after={gone}"), OPDS_CLIENT_ACCEPT, "/opds/books?page=2"),
        (format!("/opds/recent?page=2&before={gone}"), OPDS_CLIENT_ACCEPT, "/opds/recent?page=2"),
        (format!("/opds/search?q=twin&page=2&after={gone}"), OPDS_CLIENT_ACCEPT, "/opds/search?q=twin&page=2"),
        (format!("/opds/portal?page=2&after={gone}"), CHROME_ACCEPT, "/opds/portal?page=2"),
        (format!("/kindle?page=2&after={gone}"), CHROME_ACCEPT, "/kindle?page=2"),
    ] {
        let fetched = fetch(&app, &uri, accept).await;
        assert_eq!(fetched.status, StatusCode::SEE_OTHER, "{uri}");
        assert_eq!(fetched.location.as_deref(), Some(target), "{uri}");
    }
}

#[tokio::test]
async fn contradictory_or_misplaced_anchors_get_the_html_error_page() {
    let app = library_with_ties(12).await;
    let id = Uuid::new_v4();
    for uri in [
        format!("/?page=2&after={id}&before={id}"),
        format!("/?page=1&after={id}"),
        format!("/?after={id}"),
        "/?page=2&after=not-a-uuid".to_string(),
        format!("/kindle?page=2&after={id}&before={id}"),
    ] {
        let fetched = fetch(&app, &uri, CHROME_ACCEPT).await;
        assert_eq!(fetched.status, StatusCode::BAD_REQUEST, "{uri}");
        assert!(fetched.body.starts_with("<!DOCTYPE html>"), "{uri} must answer with the HTML error page");
    }
    let feed = fetch(&app, &format!("/opds/books?page=2&after={id}&before={id}"), OPDS_CLIENT_ACCEPT).await;
    assert_eq!(feed.status, StatusCode::BAD_REQUEST);
}
