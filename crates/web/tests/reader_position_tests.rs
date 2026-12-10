mod support;

use axum::body::Body;
use axum::http::header::{ACCEPT, CACHE_CONTROL, LOCATION};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::Router;
use http_body_util::BodyExt;
use support::reader_fixtures::epub_with_extra;
use support::{upload_epub, TestApp};
use tower::ServiceExt;
use url::Url;
use uuid::Uuid;
use web::reader_limits::ReaderClient;
use web::reader_positions::{ReaderNavigation, ReaderPositions, ReaderView};
use zip::CompressionMethod;

const BROWSER_DOCUMENT_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const BROWSER_FETCH_ACCEPT: &str = "*/*";

async fn get(router: &Router, uri: &str, accept: &str) -> Response {
    router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, accept)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn text_of(response: Response) -> String {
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

fn chapter(body: &str) -> Vec<u8> {
    format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body>{body}</body></html>"#)
        .into_bytes()
}

fn cross_linked_book() -> Vec<u8> {
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Cross Linked</dc:title><dc:creator>Link Author</dc:creator><dc:identifier id="id">cross-linked</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="one" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="two" href="text/ch2.xhtml" media-type="application/xhtml+xml"/><item id="three" href="ch3.xhtml" media-type="application/xhtml+xml"/><item id="notes" href="notes.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="one"/><itemref idref="two"/><itemref idref="three"/></spine></package>"#;
    let first = chapter(
        r#"<p>first chapter</p><a id="to-second" href="text/ch2.xhtml#part">second</a><a id="to-notes" href="notes.xhtml">notes</a>"#,
    );
    let second =
        chapter(r#"<p id="part">second chapter</p><a id="to-third" href="../ch3.xhtml">third</a>"#);
    let third = chapter("<p>third chapter</p>");
    let notes = chapter("<p>notes outside the spine</p>");
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        ("OEBPS/ch1.xhtml", CompressionMethod::Deflated, &first),
        ("OEBPS/text/ch2.xhtml", CompressionMethod::Deflated, &second),
        ("OEBPS/ch3.xhtml", CompressionMethod::Deflated, &third),
        ("OEBPS/notes.xhtml", CompressionMethod::Deflated, &notes),
    ])
}

fn link_target(document: &str, id: &str) -> String {
    let marker = format!(r#"id="{id}" href=""#);
    let start = document
        .find(&marker)
        .unwrap_or_else(|| panic!("no link {id} in {document}"))
        + marker.len();
    let end = document[start..].find('"').unwrap();
    document[start..start + end].to_string()
}

async fn position(app: &TestApp, file_id: Uuid, view_id: Uuid) -> Option<u64> {
    let response = get(
        &app.router,
        &format!("/api/books/{file_id}/reader-position/{view_id}"),
        BROWSER_FETCH_ACCEPT,
    )
    .await;
    match response.status() {
        StatusCode::OK => {
            assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
            let json: serde_json::Value = serde_json::from_str(&text_of(response).await).unwrap();
            Some(json["page"].as_u64().unwrap())
        }
        StatusCode::NOT_FOUND => None,
        other => panic!("reader position answered {other}"),
    }
}

async fn follow_link(app: &TestApp, document_url: &Url, document: &str, id: &str) -> (Url, String) {
    let target = document_url.join(&link_target(document, id)).unwrap();
    let response = get(
        &app.anonymous_router,
        target.path(),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK, "{target}");
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store", "{target}");
    (target, text_of(response).await)
}

#[tokio::test]
async fn links_followed_inside_the_frame_move_the_reader_position() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, cross_linked_book()).await;
    let view_id = Uuid::new_v4();
    assert_eq!(position(&app, file_id, view_id).await, None);

    let redirect = get(
        &app.router,
        &format!("/api/books/{file_id}/chapter-html/0?theme=dark&font=18&view={view_id}"),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    let first_url = Url::parse("http://localhost/")
        .unwrap()
        .join(redirect.headers()[LOCATION].to_str().unwrap())
        .unwrap();
    assert_eq!(position(&app, file_id, view_id).await, Some(0));

    let response = get(
        &app.anonymous_router,
        first_url.path(),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let first = text_of(response).await;
    assert!(first.contains("first chapter"));

    let (second_url, second) = follow_link(&app, &first_url, &first, "to-second").await;
    assert!(second.contains("second chapter"), "{second}");
    assert_eq!(position(&app, file_id, view_id).await, Some(1));

    let (_, third) = follow_link(&app, &second_url, &second, "to-third").await;
    assert!(third.contains("third chapter"), "{third}");
    assert_eq!(position(&app, file_id, view_id).await, Some(2));

    let (_, notes) = follow_link(&app, &first_url, &first, "to-notes").await;
    assert!(notes.contains("notes outside the spine"), "{notes}");
    assert_eq!(position(&app, file_id, view_id).await, Some(2));

    assert_eq!(position(&app, file_id, Uuid::new_v4()).await, None);
}

async fn open_chapter(app: &TestApp, file_id: Uuid, view_id: Uuid, page: usize, turn: u64) -> Url {
    let redirect = get(
        &app.router,
        &format!("/api/books/{file_id}/chapter-html/{page}?theme=dark&font=18&view={view_id}&turn={turn}"),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    Url::parse("http://localhost/")
        .unwrap()
        .join(redirect.headers()[LOCATION].to_str().unwrap())
        .unwrap()
}

#[tokio::test]
async fn a_late_answer_to_an_earlier_navigation_does_not_move_the_position_back() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, cross_linked_book()).await;
    let view_id = Uuid::new_v4();

    let earlier_url = open_chapter(&app, file_id, view_id, 1, 1).await;
    let later_url = open_chapter(&app, file_id, view_id, 0, 2).await;
    let later = get(
        &app.anonymous_router,
        later_url.path(),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(later.status(), StatusCode::OK);
    let later_document = text_of(later).await;
    assert!(later_document.contains("first chapter"));

    let earlier = get(
        &app.anonymous_router,
        earlier_url.path(),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(earlier.status(), StatusCode::OK);
    assert!(text_of(earlier).await.contains("second chapter"));
    assert_eq!(position(&app, file_id, view_id).await, Some(0));

    open_chapter(&app, file_id, view_id, 2, 1).await;
    assert_eq!(position(&app, file_id, view_id).await, Some(0));

    let (_, second) = follow_link(&app, &later_url, &later_document, "to-second").await;
    assert!(second.contains("second chapter"), "{second}");
    assert_eq!(position(&app, file_id, view_id).await, Some(1));

    open_chapter(&app, file_id, view_id, 2, 3).await;
    assert_eq!(position(&app, file_id, view_id).await, Some(2));
}

#[tokio::test]
async fn another_reader_cannot_read_or_move_a_foreign_position() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, cross_linked_book()).await;
    let view_id = Uuid::new_v4();
    let redirect = get(
        &app.router,
        &format!("/api/books/{file_id}/chapter-html/1?view={view_id}"),
        BROWSER_DOCUMENT_ACCEPT,
    )
    .await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);

    let anonymous = get(
        &app.anonymous_router,
        &format!("/api/books/{file_id}/reader-position/{view_id}"),
        BROWSER_FETCH_ACCEPT,
    )
    .await;
    assert!(
        anonymous.status().is_client_error(),
        "{}",
        anonymous.status()
    );
    assert_eq!(position(&app, file_id, view_id).await, Some(1));
}

#[test]
fn remembered_positions_stay_bounded_and_forget_the_oldest_reader_first() {
    let positions = ReaderPositions::new(3);
    let views: Vec<ReaderView> = (0..5)
        .map(|_| ReaderView {
            holder: ReaderClient::Anonymous,
            file_id: Uuid::new_v4(),
            view_id: Uuid::new_v4(),
        })
        .collect();
    for (page, view) in views.iter().enumerate() {
        positions.record(
            ReaderNavigation {
                view: view.clone(),
                turn: 0,
            },
            page,
        );
    }
    positions.record(
        ReaderNavigation {
            view: views[4].clone(),
            turn: 0,
        },
        9,
    );
    assert_eq!(positions.len(), 3);
    assert_eq!(positions.current(&views[0]), None);
    assert_eq!(positions.current(&views[1]), None);
    assert_eq!(positions.current(&views[2]), Some(2));
    assert_eq!(positions.current(&views[4]), Some(9));
}
