mod support;

use axum::http::StatusCode;
use domain::UserRole;
use serde_json::{json, Value};
use support::{epub_with_chapters, upload_epub, Client, TestApp};
use uuid::Uuid;

const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>text</p></body></html>"#;

async fn book(app: &TestApp, title: &str) -> (Uuid, Uuid) {
    let file_id = upload_epub(
        app,
        epub_with_chapters(title, "Octavia E. Butler", &[CHAPTER; 2]),
    )
    .await;
    (app.book_id_of(file_id).await, file_id)
}

async fn member<'a>(app: &'a TestApp, name: &str) -> Client<'a> {
    Client {
        app,
        session: app.session_of_new_user(name, UserRole::Member).await,
    }
}

async fn status_of(client: &Client<'_>, book_id: Uuid) -> Value {
    let (status, body) = client
        .send("GET", &format!("/api/books/{book_id}/reading-status"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str::<Value>(&body).unwrap()["status"].clone()
}

async fn set_status(client: &Client<'_>, book_id: Uuid, code: &str) -> (StatusCode, String) {
    client
        .send(
            "PUT",
            &format!("/api/books/{book_id}/reading-status"),
            Some(json!({ "status": code })),
        )
        .await
}

#[tokio::test]
async fn each_reader_keeps_their_own_status_for_a_book() {
    let app = TestApp::builder().file_database().build().await;
    let (book_id, _) = book(&app, "Kindred").await;
    let lauren = member(&app, "lauren").await;
    let dana = member(&app, "dana").await;

    assert_eq!(status_of(&lauren, book_id).await, Value::Null);

    let (status, body) = set_status(&lauren, book_id, "want_to_read").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(status_of(&lauren, book_id).await, "want_to_read");
    assert_eq!(status_of(&dana, book_id).await, Value::Null);

    set_status(&lauren, book_id, "read").await;
    assert_eq!(status_of(&lauren, book_id).await, "read");

    let (status, _) = lauren
        .send(
            "DELETE",
            &format!("/api/books/{book_id}/reading-status"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(status_of(&lauren, book_id).await, Value::Null);
}

#[tokio::test]
async fn an_unknown_status_or_book_is_refused() {
    let app = TestApp::builder().file_database().build().await;
    let (book_id, _) = book(&app, "Dawn").await;
    let lilith = member(&app, "lilith").await;

    let (status, _) = set_status(&lilith, book_id, "skimmed").await;
    assert!(status.is_client_error(), "{status}");
    assert_eq!(status_of(&lilith, book_id).await, Value::Null);

    let (status, _) = set_status(&lilith, Uuid::new_v4(), "read").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn saving_a_reading_position_marks_the_book_as_being_read() {
    let app = TestApp::builder().file_database().build().await;
    let (unread, unread_file) = book(&app, "Parable of the Sower").await;
    let (wanted, wanted_file) = book(&app, "Parable of the Talents").await;
    let (finished, finished_file) = book(&app, "Fledgling").await;
    let olamina = member(&app, "olamina").await;
    set_status(&olamina, wanted, "want_to_read").await;
    set_status(&olamina, finished, "read").await;

    for file_id in [unread_file, wanted_file, finished_file] {
        let (status, body) = olamina
            .send(
                "PUT",
                &format!("/api/books/{file_id}/progress"),
                Some(json!({ "percentage": 0.3 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    assert_eq!(status_of(&olamina, unread).await, "reading");
    assert_eq!(status_of(&olamina, wanted).await, "reading");
    assert_eq!(status_of(&olamina, finished).await, "read");
}
