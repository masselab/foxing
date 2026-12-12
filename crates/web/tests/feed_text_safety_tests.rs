mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use xml::reader::{EventReader, XmlEvent};

async fn body_text(response: axum::response::Response) -> String {
    String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap()
}

async fn get(app: &TestApp, uri: &str) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

fn parsed_feed(xml: &str) -> Vec<XmlEvent> {
    EventReader::from_str(xml)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|error| panic!("feed is not well-formed XML: {error}\n{xml}"))
}

fn self_href(events: &[XmlEvent]) -> String {
    events
        .iter()
        .find_map(|event| match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } if name.local_name == "link"
                && attributes
                    .iter()
                    .any(|a| a.name.local_name == "rel" && a.value == "self") =>
            {
                attributes
                    .iter()
                    .find(|a| a.name.local_name == "href")
                    .map(|a| a.value.clone())
            }
            _ => None,
        })
        .expect("feed has a self link")
}

fn pdf_titled(title: &[u8]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n1 0 obj\n<< /Title (".to_vec();
    pdf.extend_from_slice(title);
    pdf.extend_from_slice(b") /Author (Control Author) >>\nendobj\ntrailer\n<< >>\n%%EOF");
    pdf
}

async fn upload_pdf(app: &TestApp, pdf: &[u8]) -> (StatusCode, String) {
    let boundary = "control-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"control.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    body.extend_from_slice(pdf);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ACCEPT, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

async fn book_id_of(app: &TestApp, file_id: uuid::Uuid) -> String {
    sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .fetch_one(&app.pool)
        .await
        .unwrap()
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

fn pdf_with_metadata(title: &[u8], author: &[u8]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n1 0 obj\n<< /Title (".to_vec();
    pdf.extend_from_slice(title);
    pdf.extend_from_slice(b") /Author (");
    pdf.extend_from_slice(author);
    pdf.extend_from_slice(b") >>\nendobj\ntrailer\n<< >>\n%%EOF");
    pdf
}

#[tokio::test]
async fn control_characters_in_an_embedded_title_or_author_become_spaces_on_upload() {
    let app = TestApp::new().await;

    let (status, body) = upload_pdf(&app, &pdf_titled(b"Ctl\x01Title")).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = upload_pdf(
        &app,
        &pdf_with_metadata(b"\x02Second\x7f\x1bBook\x03", b"Bell\x07Author\t"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let mut stored: Vec<(String, String)> = sqlx::query_as(
        "SELECT books.title, authors.name FROM books JOIN book_contributors ON book_contributors.book_id = books.id JOIN authors ON authors.id = book_contributors.author_id ORDER BY books.title",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    stored.sort();
    assert_eq!(
        stored,
        vec![
            ("Ctl Title".to_string(), "Control Author".to_string()),
            ("Second Book".to_string(), "Bell Author".to_string()),
        ]
    );
}

#[tokio::test]
async fn upload_whose_embedded_title_is_only_control_characters_is_rejected() {
    let app = TestApp::new().await;

    let (status, body) = upload_pdf(&app, &pdf_titled(b"\x01\x02")).await;

    assert!(status.is_client_error(), "{status} {body}");
    let books: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM books")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(books, 0);
}

#[tokio::test]
async fn edits_with_control_characters_are_rejected() {
    let app = TestApp::new().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Clean Title",
            "Clean Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;

    let rejected = [
        serde_json::json!({"title": "Patched\u{0002}Title", "authors": "Clean Author"}),
        serde_json::json!({"title": "Clean Title", "authors": "Bad\u{0001}Author"}),
        serde_json::json!({"title": "Clean Title", "authors": "Clean Author", "description": "Bell\u{0007}"}),
    ];
    for payload in rejected {
        assert_eq!(
            edit(&app, &book_id, payload.clone()).await,
            StatusCode::BAD_REQUEST,
            "{payload}"
        );
    }
    let accepted = serde_json::json!({"title": "Clean Title", "authors": "Clean Author", "description": "Line one\nLine\ttwo"});
    assert_eq!(edit(&app, &book_id, accepted).await, StatusCode::OK);
    let title: String = sqlx::query_scalar("SELECT title FROM books WHERE id = ?")
        .bind(&book_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(title, "Clean Title");
}

#[tokio::test]
async fn feeds_stay_well_formed_with_a_stored_control_character() {
    let app = TestApp::new().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Legacy Title",
            "Legacy Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;
    let book_id = book_id_of(&app, file_id).await;
    sqlx::query("UPDATE books SET title = ?, description = ? WHERE id = ?")
        .bind("Legacy\u{0001}Title\u{000B}X")
        .bind("Summary\u{0002}with\u{FFFF}noise")
        .bind(&book_id)
        .execute(&app.pool)
        .await
        .unwrap();

    for uri in ["/opds/books", "/opds/recent", "/opds/search?q=Legacy"] {
        let (status, xml) = get(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        parsed_feed(&xml);
        assert!(xml.contains("LegacyTitleX"), "{uri}: {xml}");
    }
}

#[tokio::test]
async fn search_feed_escapes_the_query() {
    let app = TestApp::new().await;

    let (status, xml) = get(&app, "/opds/search?q=%00").await;
    assert_eq!(status, StatusCode::OK);
    parsed_feed(&xml);

    let (status, xml) = get(&app, "/opds/search?q=Paged%20%26%20x").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        self_href(&parsed_feed(&xml)),
        "/opds/search?q=Paged%20%26%20x"
    );
}

#[tokio::test]
async fn upload_with_a_control_character_in_the_description_keeps_a_space() {
    let app = TestApp::new().await;
    let pdf = b"%PDF-1.4\n1 0 obj\n<< /Title (Form Feed Notes) /Author (Control Author) /Subject (Page\x0cBreak\tand\nlines) >>\nendobj\ntrailer\n<< >>\n%%EOF";

    let (status, body) = upload_pdf(&app, pdf).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let description: String =
        sqlx::query_scalar("SELECT description FROM books WHERE title = 'Form Feed Notes'")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(description, "Page Break\tand\nlines");
}
