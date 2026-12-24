use crate::support::calibre_library::{calibre_library_zip, calibre_upload_request, CalibreBook};
use crate::support::reader_fixtures::epub_with_extra;
use crate::support::{minimal_epub, upload_epub, TestApp};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;
use zip::CompressionMethod;

const CHAPTER: &str = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>x</p></body></html>";

async fn upload(app: &TestApp, epub: Vec<u8>) -> (StatusCode, String) {
    let boundary = "limit-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"limit.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn epub_with_description(description: &str) -> Vec<u8> {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Described</dc:title><dc:creator>Describer</dc:creator><dc:identifier id="id">described</dc:identifier><dc:description>{description}</dc:description></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#
    );
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        opf.as_bytes(),
    )])
}

async fn stored_books(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM books")
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn upload_refuses_titles_authors_and_descriptions_above_the_length_limits_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let cases = [
        (
            minimal_epub(&"T".repeat(513), "Author", CHAPTER),
            "Book title is longer than 512 characters",
        ),
        (
            minimal_epub(&"T".repeat(4 * 1024 * 1024 - 8192), "Author", CHAPTER),
            "Book title is longer than 512 characters",
        ),
        (
            minimal_epub("Title", &"A".repeat(1025), CHAPTER),
            "Author byline is longer than 1024 characters",
        ),
        (
            epub_with_description(&"word ".repeat(13_108)),
            "Book description is longer than 65536 characters",
        ),
    ];
    for (epub, expected) in cases {
        let (status, message) = upload(&app, epub).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{expected}");
        assert!(
            message.contains(expected) && message.len() < 1024,
            "{message:.300}"
        );
    }
    assert_eq!(stored_books(&app).await, 0);

    let (status, body) = upload(
        &app,
        minimal_epub(&"\u{e9}".repeat(512), &"A".repeat(1024), CHAPTER),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body:.300}");
    let (status, body) = upload(&app, epub_with_description(&"d".repeat(65_536))).await;
    assert_eq!(status, StatusCode::CREATED, "{body:.300}");
}

async fn edit(app: &TestApp, book_id: &str, payload: serde_json::Value) -> StatusCode {
    app.router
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
        .unwrap()
        .status()
}

#[tokio::test]
async fn edits_above_the_length_limits_are_refused_and_change_nothing() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Original", "Original Author", CHAPTER)).await;
    let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();

    let long_title = serde_json::json!({ "title": "T".repeat(513), "authors": "Original Author" });
    assert_eq!(
        edit(&app, &book_id, long_title).await,
        StatusCode::BAD_REQUEST
    );
    let long_author = serde_json::json!({ "title": "Original", "authors": "A".repeat(1025) });
    assert_eq!(
        edit(&app, &book_id, long_author).await,
        StatusCode::BAD_REQUEST
    );

    let stored: (String, String) = sqlx::query_as(
        "SELECT books.title, authors.name FROM books JOIN book_contributors ON book_contributors.book_id = books.id JOIN authors ON authors.id = book_contributors.author_id WHERE books.id = ?",
    )
    .bind(&book_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        ("Original".to_string(), "Original Author".to_string())
    );
    let authors: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM authors")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(authors, 1);

    let at_limit = serde_json::json!({ "title": "T".repeat(512), "authors": "A".repeat(1024) });
    assert_eq!(edit(&app, &book_id, at_limit).await, StatusCode::OK);
}

#[tokio::test]
async fn a_description_at_the_limit_can_be_saved_through_the_edit_route_in_any_script() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, minimal_epub("Described", "Describer", CHAPTER)).await;
    let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap();

    for unit in ["d", "\u{e9}", "\u{6f22}", "\u{1d11e}"] {
        let description = unit.repeat(65_536);
        let payload = serde_json::json!({ "title": "Described", "authors": "Describer", "description": description });
        assert_eq!(
            edit(&app, &book_id, payload).await,
            StatusCode::OK,
            "{unit}"
        );
        let stored: String = sqlx::query_scalar("SELECT description FROM books WHERE id = ?")
            .bind(&book_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
        assert_eq!(stored, description, "{unit}");
    }
    let above = serde_json::json!({ "title": "Described", "authors": "Describer", "description": "\u{1d11e}".repeat(65_537) });
    assert_eq!(edit(&app, &book_id, above).await, StatusCode::BAD_REQUEST);
    let oversized_body = serde_json::json!({ "title": "Described", "authors": "Describer", "description": "d".repeat(513 * 1024) });
    assert_eq!(
        edit(&app, &book_id, oversized_body).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

const ANTHOLOGY_AUTHORS: [&str; 18] = [
    "Isaac Asimov",
    "Poul Anderson",
    "Fritz Leiber",
    "Frank Herbert",
    "Ursula K. Le Guin",
    "Larry Niven",
    "Robert Silverberg",
    "Harlan Ellison",
    "Roger Zelazny",
    "Theodore Sturgeon",
    "Philip Jose Farmer",
    "Gordon R. Dickson",
    "Anne McCaffrey",
    "Samuel R. Delany",
    "Jack Vance",
    "Clifford D. Simak",
    "Walter M. Miller Jr.",
    "Daniel Keyes",
];

async fn stored_author_names(app: &TestApp) -> Vec<String> {
    sqlx::query_scalar("SELECT (SELECT group_concat(a.name, ' & ' ORDER BY bc.position) FROM book_contributors bc JOIN authors a ON a.id = bc.author_id WHERE bc.book_id = books.id) FROM books ORDER BY books.title")
        .fetch_all(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_calibre_anthology_with_18_authors_imports_with_its_whole_byline() {
    let app = TestApp::builder().file_database().build().await;
    let library = calibre_library_zip(&[CalibreBook {
        title: "The Hugo Winners Anthology",
        authors: &ANTHOLOGY_AUTHORS,
        epub: minimal_epub("The Hugo Winners Anthology", "Isaac Asimov", CHAPTER),
    }])
    .await;

    let response = app
        .router
        .clone()
        .oneshot(calibre_upload_request(&library))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let report = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(report.contains(r#""books_imported":1"#), "{report}");
    let byline = ANTHOLOGY_AUTHORS.join(" & ");
    assert!(byline.chars().count() > 256, "{}", byline.chars().count());
    assert_eq!(stored_author_names(&app).await, vec![byline]);
}

#[tokio::test]
async fn a_pdf_whose_author_entry_lists_12_authors_uploads() {
    let app = TestApp::builder().file_database().build().await;
    let authors: Vec<String> = (1..=12)
        .map(|index| format!("Researcher Number{index:02} Withalongfamilyname"))
        .collect();
    let author_entry = authors.join("; ");
    assert!(
        author_entry.chars().count() > 256,
        "{}",
        author_entry.chars().count()
    );
    let byline = authors.join(" & ");
    let pdf = format!("%PDF-1.4\n1 0 obj\n<< /Title (A Paper With Many Authors) /Author ({author_entry}) >>\nendobj\ntrailer\n<< >>\n%%EOF");
    let boundary = "pdf-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"paper.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").into_bytes();
    body.extend_from_slice(pdf.as_bytes());
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let request = Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap();

    let response = app.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(stored_author_names(&app).await, vec![byline]);
}
