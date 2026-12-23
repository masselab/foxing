mod support;

use axum::http::StatusCode;
use domain::UserRole;
use serde_json::{json, Value};
use std::time::Duration;
use support::hardcover_service::{HardcoverStandIn, HARDCOVER_USERNAME, KNOWN_ISBN};
use support::{epub_with_chapters, upload_epub, Client, TestApp};
use uuid::Uuid;

const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>text</p></body></html>"#;

async fn book(app: &TestApp, title: &str, isbn: Option<&str>) -> Uuid {
    let file_id = upload_epub(
        app,
        epub_with_chapters(title, "Terry Pratchett", &[CHAPTER]),
    )
    .await;
    let book_id = app.book_id_of(file_id).await;
    if let Some(isbn) = isbn {
        sqlx::query("INSERT INTO book_identifiers (book_id, scheme, value) VALUES (?, 'isbn', ?)")
            .bind(book_id.to_string())
            .bind(isbn)
            .execute(&app.pool)
            .await
            .unwrap();
    }
    book_id
}

async fn set_status(client: &Client<'_>, book_id: Uuid, code: &str) {
    let (status, body) = client
        .send(
            "PUT",
            &format!("/api/books/{book_id}/reading-status"),
            Some(json!({ "status": code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn reading_status(client: &Client<'_>, book_id: Uuid) -> Value {
    let (status, body) = client
        .send("GET", &format!("/api/books/{book_id}/reading-status"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str::<Value>(&body).unwrap()["status"].clone()
}

async fn connect(client: &Client<'_>) {
    let (status, _) = client
        .send("POST", "/account/hardcover/connect", None)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let mut state = link_state(client).await;
    for _ in 0..50 {
        if state != "waiting" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        state = link_state(client).await;
    }
    assert_eq!(state, "connected");
}

async fn link_state(client: &Client<'_>) -> String {
    let (status, body) = client.send("GET", "/api/hardcover/link", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str::<Value>(&body).unwrap()["state"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn account_page(client: &Client<'_>) -> String {
    let (status, body) = client.send("GET", "/account", None).await;
    assert_eq!(status, StatusCode::OK);
    body
}

#[tokio::test]
async fn without_a_client_id_the_account_page_offers_no_hardcover_sync() {
    let app = TestApp::builder().file_database().build().await;
    let reader = Client {
        app: &app,
        session: app.session_of_new_user("rincewind", UserRole::Member).await,
    };
    assert!(!account_page(&reader).await.contains(r#"id="hardcover""#));
    let (status, _) = reader
        .send("POST", "/account/hardcover/connect", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_linked_account_sends_reading_statuses_to_hardcover() {
    let hardcover = HardcoverStandIn::start().await;
    let app = TestApp::builder()
        .language("fr")
        .file_database()
        .hardcover(hardcover.config.clone())
        .build()
        .await;
    let reader = Client {
        app: &app,
        session: app.session_of_new_user("rincewind", UserRole::Member).await,
    };
    let known = book(&app, "The Colour of Magic", Some(KNOWN_ISBN)).await;
    let unlisted = book(&app, "Unlisted Tome", Some("9780000000002")).await;
    let bare = book(&app, "Bare Manuscript", None).await;
    set_status(&reader, known, "reading").await;
    set_status(&reader, unlisted, "want_to_read").await;
    set_status(&reader, bare, "read").await;

    let page = account_page(&reader).await;
    assert!(
        page.contains(r#"action="/account/hardcover/connect""#),
        "{page}"
    );

    let (status, _) = reader
        .send("POST", "/account/hardcover/connect", None)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let page = account_page(&reader).await;
    assert!(page.contains("WDJB-MJHT"), "the code to enter is shown");
    assert!(page.contains("https://hardcover.app/link"));

    let mut state = link_state(&reader).await;
    for _ in 0..50 {
        if state != "waiting" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        state = link_state(&reader).await;
    }
    assert_eq!(state, "connected");

    let added = hardcover.calls("AddToLibrary");
    assert_eq!(added.len(), 1, "only the book Hardcover knows is added");
    assert_eq!(
        added[0].variables,
        json!({ "book": 70, "edition": 7, "status": 2 })
    );
    assert_eq!(added[0].authorization, "Bearer hc_at_1");
    assert_eq!(hardcover.calls("EditionByIsbn").len(), 2);

    let page = account_page(&reader).await;
    assert!(page.contains(&format!("@{HARDCOVER_USERNAME}")), "{page}");
    assert!(
        page.contains("1 livre envoyé, 1 sans ISBN, 1 introuvable"),
        "{page}"
    );

    let stored: String = sqlx::query_scalar("SELECT access_token FROM hardcover_accounts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert!(!stored.contains("hc_at_1"), "tokens are stored encrypted");

    set_status(&reader, known, "read").await;
    let (status, _) = reader.send("POST", "/account/hardcover/sync", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let updates = hardcover.calls("SetStatus");
    assert_eq!(
        updates.len(),
        1,
        "a known entry is updated, not added again"
    );
    assert_eq!(updates[0].variables, json!({ "id": 900, "status": 3 }));
    assert_eq!(
        hardcover.calls("EditionByIsbn").len(),
        2,
        "editions found once are remembered"
    );

    let (status, _) = reader
        .send("POST", "/account/hardcover/disconnect", None)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(hardcover.revoked(), vec!["hc_rt_1".to_string()]);
    assert_eq!(link_state(&reader).await, "none");
}

#[tokio::test]
async fn each_account_links_its_own_hardcover_profile() {
    let hardcover = HardcoverStandIn::start().await;
    let app = TestApp::builder()
        .file_database()
        .hardcover(hardcover.config.clone())
        .build()
        .await;
    let other = Client {
        app: &app,
        session: app.session_of_new_user("twoflower", UserRole::Member).await,
    };
    assert_eq!(link_state(&other).await, "none");
    let (status, _) = other.send("POST", "/account/hardcover/sync", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_book_marked_read_on_hardcover_is_read_in_foxing_without_echo() {
    let hardcover = HardcoverStandIn::start().await;
    hardcover.shelve(3, "2026-01-02T10:00:00.123456+00:00");
    let app = TestApp::builder()
        .language("fr")
        .file_database()
        .hardcover(hardcover.config.clone())
        .build()
        .await;
    let reader = Client {
        app: &app,
        session: app.session_of_new_user("rincewind", UserRole::Member).await,
    };
    let known = book(&app, "The Colour of Magic", Some(KNOWN_ISBN)).await;
    let other = book(&app, "Unlisted Tome", Some("9780000000002")).await;

    connect(&reader).await;

    assert_eq!(reading_status(&reader, known).await, json!("read"));
    assert_eq!(reading_status(&reader, other).await, Value::Null);
    let pulls = hardcover.calls("LibraryChanges");
    assert_eq!(pulls[0].variables["user"], json!(42));
    assert_eq!(
        pulls[0].variables["isbns"],
        json!(["9780000000002", KNOWN_ISBN])
    );
    let page = account_page(&reader).await;
    assert!(page.contains("1 statut repris de Hardcover"), "{page}");

    let (status, _) = reader.send("POST", "/account/hardcover/sync", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert!(hardcover.calls("AddToLibrary").is_empty());
    assert!(hardcover.calls("SetStatus").is_empty());
    let pulls = hardcover.calls("LibraryChanges");
    assert_eq!(
        pulls.last().unwrap().variables["since"],
        json!("2026-01-02T10:00:00.123456+00:00")
    );

    set_status(&reader, known, "abandoned").await;
    hardcover.shelve(2, "2026-06-01T09:00:00+00:00");
    reader.send("POST", "/account/hardcover/sync", None).await;
    assert_eq!(reading_status(&reader, known).await, json!("abandoned"));
    let updates = hardcover.calls("SetStatus");
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].variables, json!({ "id": 900, "status": 5 }));
}
