mod support;

use application::BookMetadataEdit;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::DomainError;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

fn edit(title: String, authors: String, description: Option<String>) -> BookMetadataEdit {
    BookMetadataEdit {
        title,
        authors,
        description,
        series: None,
        series_index: None,
        tags: String::new(),
        ..BookMetadataEdit::default()
    }
}

async fn author_count(app: &TestApp, name: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM authors WHERE name = ?")
        .bind(name)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn book_id_of(app: &TestApp, file_id: uuid::Uuid) -> uuid::Uuid {
    let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    uuid::Uuid::parse_str(&book_id).unwrap()
}

#[tokio::test]
async fn rejected_title_creates_no_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            edit("   ".to_string(), "Brand New Author".to_string(), None),
        )
        .await;

    assert!(
        matches!(outcome, Err(DomainError::InvalidInput(_))),
        "{outcome:?}"
    );
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn failed_book_update_rolls_back_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;
    sqlx::query("CREATE TRIGGER refuse_book_updates BEFORE UPDATE ON books BEGIN SELECT RAISE(ABORT, 'refused'); END;")
        .execute(&app.pool)
        .await
        .unwrap();

    let outcome = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            edit("Renamed".to_string(), "Brand New Author".to_string(), None),
        )
        .await;

    assert!(outcome.is_err());
    assert_eq!(author_count(&app, "Brand New Author").await, 0);
}

#[tokio::test]
async fn accepted_edit_moves_the_book_to_the_new_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Original",
            "Old Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    let revised = app
        .state
        .update_book_metadata_use_case
        .execute(
            book_id,
            edit(
                " Renamed ".to_string(),
                "Brand New Author".to_string(),
                Some("About".to_string()),
            ),
        )
        .await
        .unwrap();

    assert_eq!(revised.title, "Renamed");
    let (title, author): (String, String) = sqlx::query_as(
        "SELECT b.title, a.name FROM books b JOIN book_contributors bc ON bc.book_id = b.id JOIN authors a ON a.id = bc.author_id WHERE b.id = ?",
    )
    .bind(book_id.to_string())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        (title.as_str(), author.as_str()),
        ("Renamed", "Brand New Author")
    );
}

async fn patch_book(
    app: &TestApp,
    book_id: uuid::Uuid,
    payload: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/books/{book_id}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn edit_author_through_the_api(
    app: &TestApp,
    book_id: uuid::Uuid,
    title: &str,
    author_name: &str,
) {
    let payload =
        serde_json::json!({ "title": title, "authors": author_name, "description": null });
    let (status, _) = patch_book(app, book_id, payload).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn moving_the_only_book_of_an_author_removes_that_author() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Lonely",
            "Single Book Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    edit_author_through_the_api(&app, book_id, "Lonely", "Adopting Author").await;

    assert_eq!(author_count(&app, "Single Book Author").await, 0);
    assert_eq!(author_count(&app, "Adopting Author").await, 1);
}

#[tokio::test]
async fn moving_one_of_several_books_keeps_the_author() {
    let app = TestApp::builder().file_database().build().await;
    let first = upload_epub(
        &app,
        minimal_epub(
            "First",
            "Prolific Author",
            "<html><body><p>one</p></body></html>",
        ),
    )
    .await;
    upload_epub(
        &app,
        minimal_epub(
            "Second",
            "Prolific Author",
            "<html><body><p>two</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, first).await;

    edit_author_through_the_api(&app, book_id, "First", "Adopting Author").await;

    assert_eq!(author_count(&app, "Prolific Author").await, 1);
}

#[tokio::test]
async fn an_edit_with_several_authors_keeps_their_order_and_shows_each_in_the_opds_feed() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Good Omens",
            "Neil Gaiman",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    edit_author_through_the_api(&app, book_id, "Good Omens", "Terry Pratchett & Neil Gaiman").await;

    let credited: Vec<String> = sqlx::query_scalar(
        "SELECT a.name FROM book_contributors bc JOIN authors a ON a.id = bc.author_id WHERE bc.book_id = ? ORDER BY bc.position",
    )
    .bind(book_id.to_string())
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(credited, ["Terry Pratchett", "Neil Gaiman"]);
    let author_sort: String = sqlx::query_scalar("SELECT author_sort FROM books WHERE id = ?")
        .bind(book_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(author_sort, "Pratchett, Terry & Gaiman, Neil");

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let feed = String::from_utf8(
        http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    let first = feed
        .find("<author><name>Terry Pratchett</name></author>")
        .expect(&feed);
    let second = feed
        .find("<author><name>Neil Gaiman</name></author>")
        .expect(&feed);
    assert!(first < second, "{feed}");

    edit_author_through_the_api(&app, book_id, "Good Omens", "Terry Pratchett").await;
    assert_eq!(author_count(&app, "Neil Gaiman").await, 0);
}

#[tokio::test]
async fn series_and_tags_set_in_the_editor_filter_and_order_the_catalog() {
    let app = TestApp::builder().file_database().build().await;
    let mut book_ids = Vec::new();
    for title in ["Mort", "Sourcery", "Nation"] {
        let file_id = upload_epub(
            &app,
            minimal_epub(
                title,
                "Terry Pratchett",
                "<html><body><p>x</p></body></html>",
            ),
        )
        .await;
        book_ids.push(book_id_of(&app, file_id).await);
    }
    let placements = [
        ("Mort", Some("Discworld"), "4", "Fantasy, Humour"),
        ("Sourcery", Some("discworld"), "1,5", "humour"),
        ("Nation", None, "", "Fantasy"),
    ];
    for (book_id, (title, series, index, tags)) in book_ids.iter().zip(placements) {
        let (status, body) = patch_book(
            &app,
            *book_id,
            serde_json::json!({
                "title": title,
                "authors": "Terry Pratchett",
                "series": series,
                "series_index": index,
                "tags": tags,
            }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let series_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM series")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(series_count, 1);

    let (status, by_series) = app.get_text("/?series=DISCWORLD&sort=series").await;
    assert_eq!(status, StatusCode::OK);
    let sourcery = by_series.find("Sourcery").expect("Sourcery listed");
    let mort = by_series.find("Mort").expect("Mort listed");
    assert!(sourcery < mort, "series order must follow the numbers");
    assert!(!by_series.contains("Nation"));
    assert!(by_series.contains("Discworld, n° 1,5"));
    assert!(by_series.contains("Série : DISCWORLD"));

    let (_, by_tag) = app.get_text("/fragments/books?tag=fantasy").await;
    assert!(by_tag.contains("Mort") && by_tag.contains("Nation"));
    assert!(!by_tag.contains("Sourcery"));

    let (status, _) = app.get_text("/?sort=series").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, refused) = patch_book(
        &app,
        book_ids[0],
        serde_json::json!({
            "title": "Mort",
            "authors": "Terry Pratchett",
            "series": "Discworld",
            "series_index": "-1",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    for book_id in &book_ids[..2] {
        let (status, _) = patch_book(
            &app,
            *book_id,
            serde_json::json!({ "title": "Renamed", "authors": "Terry Pratchett" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    let series_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM series")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(series_count, 0);
    let tags: Vec<String> = sqlx::query_scalar("SELECT name FROM tags")
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(tags, ["Fantasy"]);
}

#[tokio::test]
async fn publication_details_set_in_the_editor_filter_the_catalog_and_reach_the_opds_feed() {
    let app = TestApp::builder().file_database().build().await;
    let mut book_ids = Vec::new();
    for title in ["Mort", "Nation"] {
        let file_id = upload_epub(
            &app,
            minimal_epub(
                title,
                "Terry Pratchett",
                "<html><body><p>x</p></body></html>",
            ),
        )
        .await;
        book_ids.push(book_id_of(&app, file_id).await);
    }
    let (status, body) = patch_book(
        &app,
        book_ids[0],
        serde_json::json!({
            "title": "Mort",
            "authors": "Terry Pratchett",
            "publisher": "L'Atalante",
            "published": "1987-11",
            "languages": "fr, en",
            "isbn": "0-441-01359-7",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["publication"]["languages"],
        serde_json::json!(["fr", "en"])
    );

    let (status, in_french) = app.get_text("/?language=fra").await;
    assert_eq!(status, StatusCode::OK);
    assert!(in_french.contains("Mort") && !in_french.contains("Nation"));
    assert!(in_french.contains("Langue : fra"), "{in_french}");
    assert!(in_french.contains("href=\"/?language=fr\""), "{in_french}");
    let (_, by_publisher) = app
        .get_text("/fragments/books?publisher=l%27atalante")
        .await;
    assert!(by_publisher.contains("Mort") && !by_publisher.contains("Nation"));
    let (status, _) = app.get_text("/?language=klingon").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, feed) = app.get_text("/opds/books").await;
    assert_eq!(status, StatusCode::OK);
    for expected in [
        "<dc:publisher>L&apos;Atalante</dc:publisher>",
        "<dc:issued>1987-11</dc:issued>",
        "<dc:language>fr</dc:language>",
        "<dc:identifier>urn:isbn:9780441013593</dc:identifier>",
    ] {
        assert!(feed.contains(expected), "{expected} missing from {feed}");
    }

    for (payload, field) in [
        (
            serde_json::json!({ "published": "1987-13" }),
            "publication_date",
        ),
        (serde_json::json!({ "isbn": "0-441-01359-8" }), "identifier"),
        (serde_json::json!({ "languages": "fr, xx" }), "language"),
    ] {
        let mut edit = serde_json::json!({ "title": "Mort", "authors": "Terry Pratchett" });
        edit.as_object_mut()
            .unwrap()
            .extend(payload.as_object().unwrap().clone());
        let (status, refused) = patch_book(&app, book_ids[0], edit).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(refused["invalid_input"]["field"], field, "{refused}");
    }

    let (status, _) = patch_book(
        &app,
        book_ids[0],
        serde_json::json!({ "title": "Mort", "authors": "Terry Pratchett" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let publishers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM publishers")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(publishers, 0);
    let languages: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM book_languages WHERE book_id = ?")
            .bind(book_ids[0].to_string())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(languages, 0);
}
