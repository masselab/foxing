mod support;

use axum::http::StatusCode;
use domain::UserRole;
use serde_json::{json, Value};
use support::{epub_with_chapters, upload_epub, Client, TestApp};
use uuid::Uuid;

const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>text</p></body></html>"#;

async fn three_chapter_book(app: &TestApp) -> Uuid {
    upload_epub(
        app,
        epub_with_chapters(
            "The Left Hand of Darkness",
            "Ursula K. Le Guin",
            &[CHAPTER; 3],
        ),
    )
    .await
}

fn parsed(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or(Value::Null)
}

async fn member<'a>(app: &'a TestApp, name: &str) -> Client<'a> {
    Client {
        app,
        session: app.session_of_new_user(name, UserRole::Member).await,
    }
}

#[tokio::test]
async fn each_reader_keeps_their_own_place_in_a_book() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = three_chapter_book(&app).await;
    let genly = member(&app, "genly").await;
    let estraven = member(&app, "estraven").await;
    let progress = format!("/api/books/{file_id}/progress");

    let (status, body) = genly.send("GET", &progress, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parsed(&body), Value::Null);

    let (status, body) = genly
        .send(
            "PUT",
            &progress,
            Some(json!({ "chapter": 1, "chapter_progress": 0.5 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(parsed(&body)["percentage"], 0.5);

    let (_, body) = genly.send("GET", &progress, None).await;
    let saved = parsed(&body);
    assert_eq!(saved["chapter"], 1, "{saved}");
    assert_eq!(saved["chapter_progress"], 0.5);
    assert_eq!(estraven.send("GET", &progress, None).await.1, "null");

    let (status, body) = estraven
        .send("PUT", &progress, Some(json!({ "percentage": 0.9 })))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(parsed(&body)["chapter"], Value::Null);
    let (_, page) = estraven
        .app
        .get_text_as(&format!("/reader/{file_id}"), &estraven.session)
        .await;
    assert!(
        page.contains(">3 / 3<"),
        "a percentage-only place opens its chapter"
    );

    let (_, page) = genly
        .app
        .get_text_as(&format!("/reader/{file_id}"), &genly.session)
        .await;
    assert!(
        page.contains(">2 / 3<"),
        "the reader reopens on the saved chapter"
    );
}

#[tokio::test]
async fn a_place_outside_the_book_or_malformed_is_refused() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = three_chapter_book(&app).await;
    let reader = member(&app, "shevek").await;
    let progress = format!("/api/books/{file_id}/progress");

    for refused in [
        json!({ "chapter": 3, "chapter_progress": 0.0 }),
        json!({ "chapter": 0, "chapter_progress": 1.5 }),
        json!({ "chapter": 0 }),
        json!({ "percentage": -0.1 }),
        json!({}),
        json!({ "chapter": 0, "chapter_progress": 0.1, "extra": true }),
    ] {
        let (status, body) = reader.send("PUT", &progress, Some(refused.clone())).await;
        assert!(
            status.is_client_error(),
            "{refused} answered {status}: {body}"
        );
    }
    let missing = format!("/api/books/{}/progress", Uuid::new_v4());
    let (status, _) = reader
        .send("PUT", &missing, Some(json!({ "percentage": 0.2 })))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let anonymous = Client {
        app: &app,
        session: "not-a-session".to_string(),
    };
    let (status, _) = anonymous
        .send("PUT", &progress, Some(json!({ "percentage": 0.2 })))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn bookmarks_are_private_ordered_and_removable_by_their_owner_only() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = three_chapter_book(&app).await;
    let owner = member(&app, "tenar").await;
    let other = member(&app, "ged").await;
    let bookmarks = format!("/api/books/{file_id}/bookmarks");

    for (chapter, progress, label) in [(2, 0.1, "Late"), (0, 0.75, "  The\n tombs  ")] {
        let (status, body) = owner
            .send(
                "POST",
                &bookmarks,
                Some(json!({ "chapter": chapter, "chapter_progress": progress, "label": label })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = owner
        .send(
            "POST",
            &bookmarks,
            Some(json!({ "chapter": 7, "chapter_progress": 0.0, "label": "Nowhere" })),
        )
        .await;
    assert!(status.is_client_error(), "{body}");

    let (_, body) = owner.send("GET", &bookmarks, None).await;
    let listed = parsed(&body);
    let labels: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|bookmark| bookmark["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["The tombs", "Late"]);
    assert_eq!(other.send("GET", &bookmarks, None).await.1, "[]");

    let first = listed[0]["id"].as_str().unwrap().to_string();
    let (status, _) = other
        .send("DELETE", &format!("/api/bookmarks/{first}"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = owner
        .send("DELETE", &format!("/api/bookmarks/{first}"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, page) = app
        .get_text_as(&format!("/reader/{file_id}"), &owner.session)
        .await;
    assert!(
        page.contains("Late") && !page.contains("The tombs"),
        "the reader page carries the remaining bookmark"
    );
}
