mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::online_metadata::{OnlineLookupLimits, OnlineMetadataServices};
use serde_json::{json, Value};
use std::time::Duration;
use support::metadata_services::{
    Behaviour, MetadataStandIns, GOOGLE_BOOKS_KEY, NOT_AN_IMAGE_COVER,
};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use uuid::Uuid;

async fn app_with(stand_ins: &MetadataStandIns) -> TestApp {
    TestApp::builder()
        .file_database()
        .online_metadata(stand_ins.services())
        .online_lookup_limits(OnlineLookupLimits {
            timeout: Duration::from_millis(500),
            ..OnlineLookupLimits::default()
        })
        .build()
        .await
}

async fn send(app: &TestApp, request: Request<Body>) -> (StatusCode, Vec<u8>) {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, body.to_vec())
}

async fn look_up(app: &TestApp, title: &str, author: &str) -> (StatusCode, Value) {
    let uri = format!(
        "/api/metadata/lookup?{}",
        form_urlencoded::Serializer::new(String::new())
            .append_pair("title", title)
            .append_pair("author", author)
            .finish()
    );
    let (status, body) = send(app, Request::get(uri).body(Body::empty()).unwrap()).await;
    (status, serde_json::from_slice(&body).unwrap())
}

async fn apply_cover(app: &TestApp, book_id: Uuid, source: &str, reference: &str) -> StatusCode {
    let request = Request::put(format!("/api/books/{book_id}/cover"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"source": source, "reference": reference}).to_string(),
        ))
        .unwrap();
    send(app, request).await.0
}

async fn uploaded_book(app: &TestApp) -> Uuid {
    let file_id = upload_epub(
        app,
        minimal_epub(
            "Dune",
            "Frank Herbert",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    app.book_id_of(file_id).await
}

async fn stored_cover_path(app: &TestApp, book_id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT cover_path FROM books WHERE id = ?")
        .bind(book_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

fn source<'a>(answer: &'a Value, name: &str) -> &'a Value {
    answer["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|source| source["source"] == name)
        .unwrap_or_else(|| panic!("no {name} in {answer}"))
}

#[tokio::test]
async fn a_lookup_returns_candidates_from_each_service() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, answer) = look_up(&app, "Dune", "Frank Herbert").await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    let open_library = &source(&answer, "open_library")["candidates"];
    assert_eq!(open_library.as_array().unwrap().len(), 2, "{answer}");
    assert_eq!(
        open_library[0],
        json!({
            "source": "open_library",
            "title": "Dune",
            "authors": ["Frank Herbert"],
            "description": "A desert planet and its spice.",
            "publisher": "Pocket",
            "published": "2021",
            "languages": ["fr"],
            "isbn": "9782266320481",
            "cover": "43"
        })
    );
    assert_eq!(open_library[1]["published"], "1969");
    assert_eq!(open_library[1]["cover"], Value::Null);
    let google_books = &source(&answer, "google_books")["candidates"];
    assert_eq!(
        google_books[0],
        json!({
            "source": "google_books",
            "title": "Dune : Le cycle de Dune 1",
            "authors": ["Frank Herbert"],
            "description": "Sur Arrakis, l'épice.",
            "publisher": "Robert Laffont",
            "published": "2012-03-01",
            "languages": ["fr"],
            "isbn": "9782221127568",
            "cover": "gb-Dune_1"
        })
    );
}

#[tokio::test]
async fn only_the_title_and_author_leave_the_server() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    look_up(&app, "Dune", "Frank Herbert").await;

    let searches: Vec<_> = stand_ins
        .requests()
        .into_iter()
        .filter(|request| request.starts_with("/search.json") || request.starts_with("/books/v1"))
        .collect();
    assert_eq!(searches.len(), 2, "{searches:?}");
    assert!(
        searches
            .iter()
            .any(|request| request.starts_with("/search.json?fields=")
                && request.ends_with("&lang=en&limit=5&q=Dune Frank Herbert")),
        "{searches:?}"
    );
    assert!(
        searches.iter().any(|request| request
            .contains("q=intitle:\"Dune\" inauthor:\"Frank Herbert\"")
            && request.contains(&format!("key={GOOGLE_BOOKS_KEY}"))),
        "{searches:?}"
    );
}

#[tokio::test]
async fn only_the_first_author_of_a_byline_is_searched() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, _) = look_up(&app, "De bons présages", "Terry Pratchett & Neil Gaiman").await;

    assert_eq!(status, StatusCode::OK);
    let requests = stand_ins.requests();
    assert!(
        requests
            .iter()
            .any(|request| request.ends_with("&q=De bons présages Terry Pratchett")),
        "{requests:?}"
    );
    assert!(
        requests
            .iter()
            .any(|request| request.contains("inauthor:\"Terry Pratchett\"")),
        "{requests:?}"
    );
}

#[tokio::test]
async fn google_books_without_an_api_key_is_reported_and_not_called() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let services = OnlineMetadataServices {
        google_books_api_key: None,
        ..stand_ins.services()
    };
    let app = TestApp::builder().online_metadata(services).build().await;

    let (status, answer) = look_up(&app, "Dune", "Frank Herbert").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        source(&answer, "google_books")["failed"]["problem"],
        "not_configured"
    );
    assert!(
        !stand_ins
            .requests()
            .iter()
            .any(|request| request.starts_with("/books/v1")),
        "{:?}",
        stand_ins.requests()
    );
}

#[tokio::test]
async fn a_lookup_needs_a_title() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, _) = look_up(&app, "   ", "Frank Herbert").await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(stand_ins.requests().is_empty());
}

#[tokio::test]
async fn a_failing_service_is_reported_next_to_the_other_one() {
    let stand_ins = MetadataStandIns::start(Behaviour::FailsWithStatus, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, answer) = look_up(&app, "Dune", "Frank Herbert").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        source(&answer, "open_library")["failed"],
        json!({
            "problem": "error_status",
            "status": 500,
            "detail": "answered HTTP 500 Internal Server Error"
        })
    );
    assert_eq!(
        source(&answer, "google_books")["candidates"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn a_service_that_times_out_or_answers_too_much_is_reported() {
    let stand_ins = MetadataStandIns::start(Behaviour::Hangs, Behaviour::AnswersTooMuch).await;
    let app = app_with(&stand_ins).await;

    let (status, answer) = look_up(&app, "Dune", "Frank Herbert").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        source(&answer, "open_library")["failed"]["problem"],
        "timed_out"
    );
    assert_eq!(
        source(&answer, "google_books")["failed"]["problem"],
        "too_large"
    );
}

#[tokio::test]
async fn an_unreachable_service_is_reported() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let mut services = stand_ins.services();
    services.google_books.set_port(Some(9)).unwrap();
    let app = TestApp::builder().online_metadata(services).build().await;

    let (_, answer) = look_up(&app, "Dune", "Frank Herbert").await;

    assert_eq!(
        source(&answer, "google_books")["failed"]["problem"],
        "unreachable"
    );
}

#[tokio::test]
async fn a_lookup_changes_nothing_in_the_library() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;
    let book_id = uploaded_book(&app).await;

    look_up(&app, "Dune", "Frank Herbert").await;

    let book = app
        .state
        .book_repo
        .get_by_id(book_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(book.description, None);
    assert_eq!(book.cover_path, None);
}

#[tokio::test]
async fn a_candidate_cover_is_previewed_through_the_server() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, body) = send(
        &app,
        Request::get("/api/metadata/covers/google_books/gb-Dune_1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.starts_with(b"\x89PNG"));
    assert!(stand_ins
        .requests()
        .iter()
        .any(|request| request.starts_with("/books/content?id=gb-Dune_1&img=1")));
}

#[tokio::test]
async fn a_cover_reference_that_is_not_an_identifier_is_refused() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;

    let (status, _) = send(
        &app,
        Request::get("/api/metadata/covers/open_library/..%2F..%2Fadmin")
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(stand_ins.requests().is_empty());
}

#[tokio::test]
async fn choosing_a_candidate_cover_stores_it_as_the_book_cover() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;
    let book_id = uploaded_book(&app).await;

    let status = apply_cover(&app, book_id, "open_library", "43").await;

    assert_eq!(status, StatusCode::OK);
    let cover_path = stored_cover_path(&app, book_id).await.expect("a cover");
    assert!(cover_path.ends_with("/cover.png"), "{cover_path}");
    let (status, body) = send(
        &app,
        Request::get(format!("/api/covers/{book_id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.starts_with(b"\x89PNG"));
}

#[tokio::test]
async fn a_cover_that_is_not_a_valid_image_is_refused() {
    let stand_ins = MetadataStandIns::start(Behaviour::Answers, Behaviour::Answers).await;
    let app = app_with(&stand_ins).await;
    let book_id = uploaded_book(&app).await;

    let status = apply_cover(&app, book_id, "open_library", NOT_AN_IMAGE_COVER).await;

    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(stored_cover_path(&app, book_id).await, None);
    let book_dir = app.dir.path().join("library");
    let leftovers: Vec<_> = walk(&book_dir)
        .into_iter()
        .filter(|path| path.contains("cover"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                walk(&path)
            } else {
                vec![path.display().to_string()]
            }
        })
        .collect()
}
