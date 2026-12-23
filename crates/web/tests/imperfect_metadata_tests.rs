mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use support::TestApp;
use tower::ServiceExt;
use zip::write::SimpleFileOptions;

const BARE_PDF: &[u8] = b"%PDF-1.4\ntrailer\n<< >>\n%%EOF";

fn epub_described_by(metadata: &str) -> Vec<u8> {
    let package = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">{metadata}</metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#
    );
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ),
        ("OEBPS/content.opf", package.as_str()),
        (
            "OEBPS/ch1.xhtml",
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>x</p></body></html>",
        ),
    ] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut writer, content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn upload(file_name: &str, content: &[u8], accept: &str) -> Request<Body> {
    let mut body = format!(
        "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(content);
    body.extend_from_slice(b"\r\n--b--\r\n");
    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=b")
        .header(header::ACCEPT, accept)
        .body(Body::from(body))
        .unwrap()
}

async fn uploaded(app: &TestApp, file_name: &str, content: &[u8]) -> Value {
    let request = upload(file_name, content, "application/json");
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert_eq!(status, StatusCode::CREATED, "{file_name}: {body}");
    serde_json::from_str(&body).unwrap()
}

fn author_names(book: &Value) -> Vec<&str> {
    book["contributors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|contributor| contributor["author"]["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn an_epub_with_unusable_details_is_added_without_them() {
    let app = TestApp::builder().file_database().build().await;
    let epub = epub_described_by(
        r#"<dc:title>Rough</dc:title><dc:creator>Someone</dc:creator><dc:language>Klingonese</dc:language><dc:language>English</dc:language><dc:date>May 2011</dc:date><dc:identifier opf:scheme="ISBN">9780441013590</dc:identifier><dc:publisher>Kept</dc:publisher>"#,
    );

    let book = uploaded(&app, "rough.epub", &epub).await;

    assert_eq!(book["title"], "Rough");
    assert_eq!(book["publication"]["publisher"], "Kept");
    assert_eq!(book["publication"]["languages"], json!(["en"]));
    assert_eq!(book["publication"]["published"], Value::Null);
    assert_eq!(
        book["fields_to_check"],
        json!(["publication_date", "language", "identifier"])
    );
}

#[tokio::test]
async fn a_file_with_complete_details_has_nothing_to_check() {
    let app = TestApp::builder().file_database().build().await;
    let epub = epub_described_by("<dc:title>Clean</dc:title><dc:creator>Someone</dc:creator>");

    let book = uploaded(&app, "clean.epub", &epub).await;

    assert_eq!(book.get("fields_to_check"), None);
}

#[tokio::test]
async fn a_pdf_without_metadata_is_named_after_its_file() {
    let app = TestApp::builder().file_database().build().await;

    let named = uploaded(&app, "Leo Tolstoy - War and Peace.pdf", BARE_PDF).await;
    assert_eq!(named["title"], "War and Peace");
    assert_eq!(author_names(&named), ["Leo Tolstoy"]);
    assert_eq!(named["fields_to_check"], json!(["book_title", "author"]));

    let mut other = BARE_PDF.to_vec();
    other.extend_from_slice(b"\n");
    let manual = uploaded(&app, "washing machine.pdf", &other).await;
    assert_eq!(manual["title"], "washing machine");
    assert!(author_names(&manual).is_empty());
}

#[tokio::test]
async fn a_book_without_an_author_is_listed_and_can_be_edited_without_one() {
    let app = TestApp::builder().file_database().build().await;
    let epub = epub_described_by("<dc:title>Anonymous Tales</dc:title>");
    let request = upload("tales.epub", &epub, "text/html");

    let response = app.router.clone().oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert_eq!(location, "/?uploaded=1&to_check=author");
    let (status, page) = app.get_text(location).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("No author"), "{page}");
    assert!(
        page.contains("Details missing or unusable in the file: author."),
        "{page}"
    );
    for sorted in ["/?sort=author", "/opds/books"] {
        let (status, body) = app.get_text(sorted).await;
        assert_eq!(status, StatusCode::OK, "{sorted}");
        assert!(body.contains("Anonymous Tales"), "{sorted}: {body}");
    }

    let (_, books) = app.get_text("/api/books").await;
    let books: Value = serde_json::from_str(&books).unwrap();
    let edit = |authors: &str| {
        Request::builder()
            .method("PATCH")
            .uri(format!("/api/books/{}", books[0]["id"].as_str().unwrap()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"title": "Tales", "authors": authors, "tags": "", "languages": ""})
                    .to_string(),
            ))
            .unwrap()
    };
    for (authors, expected) in [
        ("", StatusCode::OK),
        ("Marie", StatusCode::OK),
        ("", StatusCode::BAD_REQUEST),
    ] {
        let response = app.router.clone().oneshot(edit(authors)).await.unwrap();
        assert_eq!(response.status(), expected, "{authors:?}");
    }
}
