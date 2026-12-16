mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

fn multi_upload(files: &[(&str, Vec<u8>)], accept: &str) -> Request<Body> {
    let boundary = "multi-boundary";
    let mut body = Vec::new();
    for (file_name, bytes) in files {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, accept)
        .body(Body::from(body))
        .unwrap()
}

fn epub(title: &str) -> Vec<u8> {
    minimal_epub(title, "Multi Author", "<html><body><p>x</p></body></html>")
}

async fn titles(app: &TestApp) -> Vec<String> {
    let (status, body) = app.get_text("/api/books").await;
    assert_eq!(status, StatusCode::OK);
    let books: Value = serde_json::from_str(&body).unwrap();
    let mut titles: Vec<String> = books
        .as_array()
        .unwrap()
        .iter()
        .map(|book| book["title"].as_str().unwrap().to_string())
        .collect();
    titles.sort();
    titles
}

async fn send(app: &TestApp, request: Request<Body>) -> (StatusCode, Option<String>, String) {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, location, String::from_utf8(body.to_vec()).unwrap())
}

async fn catalog_page(app: &TestApp, location: &str, language: &str) -> String {
    let request = Request::builder()
        .uri(location)
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .body(Body::empty())
        .unwrap();
    send(app, request).await.2
}

fn files_under(path: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

#[tokio::test]
async fn dropping_two_ebooks_from_the_browser_adds_both_and_says_so() {
    let app = TestApp::builder().file_database().build().await;

    let (status, location, _) = send(
        &app,
        multi_upload(
            &[
                ("first.epub", epub("First Drop")),
                ("second.epub", epub("Second Drop")),
            ],
            BROWSER_ACCEPT,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    let location = location.unwrap();
    assert_eq!(location, "/?uploaded=2");
    assert_eq!(titles(&app).await, vec!["First Drop", "Second Drop"]);
    let english = catalog_page(&app, &location, "en").await;
    assert!(
        english.contains("2 books added to the library."),
        "{english}"
    );
    let french = catalog_page(&app, &location, "fr").await;
    assert!(
        french.contains("2 livres ajoutés à la bibliothèque."),
        "{french}"
    );
}

#[tokio::test]
async fn a_refused_file_is_reported_without_rolling_back_the_others() {
    let app = TestApp::builder().file_database().build().await;
    let duplicate = epub("Already Here");
    upload_epub(&app, duplicate.clone()).await;
    let before = files_under(&app.dir.path().join("library"));

    let (status, location, _) = send(
        &app,
        multi_upload(
            &[
                ("new.epub", epub("Fresh Book")),
                ("again.epub", duplicate),
                ("broken.epub", b"not a zip archive".to_vec()),
            ],
            BROWSER_ACCEPT,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    let location = location.unwrap();
    assert_eq!(location, "/?uploaded=1&upload_error=duplicate,unreadable");
    assert_eq!(titles(&app).await, vec!["Already Here", "Fresh Book"]);
    let english = catalog_page(&app, &location, "en").await;
    for expected in [
        "1 book added to the library.",
        "1 file refused: already in the library.",
        "1 file refused: unreadable, damaged or protected.",
    ] {
        assert!(english.contains(expected), "{expected}: {english}");
    }
    let french = catalog_page(&app, &location, "fr").await;
    for expected in [
        "1 livre ajouté à la bibliothèque.",
        "1 fichier refusé : déjà dans la bibliothèque.",
        "1 fichier refusé : illisible, corrompu ou protégé.",
    ] {
        assert!(french.contains(expected), "{expected}: {french}");
    }
    let after = files_under(&app.dir.path().join("library"));
    assert_eq!(after.len(), before.len() + 1, "{before:?} -> {after:?}");
    assert!(
        !after.iter().any(|name| name.contains("broken")),
        "{after:?}"
    );
}

#[tokio::test]
async fn the_json_api_answers_one_result_per_file_when_several_are_sent() {
    let app = TestApp::builder().file_database().build().await;
    let duplicate = epub("Api Duplicate");
    upload_epub(&app, duplicate.clone()).await;

    let (status, _, body) = send(
        &app,
        multi_upload(
            &[
                ("one.epub", epub("Api One")),
                ("dup.epub", duplicate),
                ("notes.txt", b"plain".to_vec()),
            ],
            "application/json",
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let results: Value = serde_json::from_str(&body).unwrap();
    let results = results.as_array().unwrap();
    assert_eq!(results.len(), 3, "{body}");
    assert_eq!(results[0]["file_name"], "one.epub");
    assert_eq!(results[0]["status"], "added");
    assert_eq!(results[0]["book"]["title"], "Api One");
    assert_eq!(results[1]["file_name"], "dup.epub");
    assert_eq!(results[1]["status"], "duplicate");
    assert!(results[1]["error"].is_string(), "{body}");
    assert_eq!(results[2]["status"], "unsupported");
    assert_eq!(titles(&app).await, vec!["Api Duplicate", "Api One"]);
}

#[tokio::test]
async fn a_single_browser_upload_says_that_the_book_was_added() {
    let app = TestApp::builder().file_database().build().await;

    let (status, location, _) = send(
        &app,
        multi_upload(&[("only.epub", epub("Only One"))], BROWSER_ACCEPT),
    )
    .await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    let location = location.unwrap();
    assert_eq!(location, "/?uploaded=1");
    let english = catalog_page(&app, &location, "en").await;
    assert!(
        english.contains("1 book added to the library."),
        "{english}"
    );
}
