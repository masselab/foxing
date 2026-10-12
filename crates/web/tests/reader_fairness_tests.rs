mod support;

use axum::body::Body;
use axum::http::header::COOKIE;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::Router;
use futures_util::future::join_all;
use http_body_util::BodyExt;
use infrastructure::reader::ReaderLimits;
use std::future::IntoFuture;
use std::time::Duration;
use support::reader_fixtures::{epub_with_extra, granted_prefix, SMALL_CHAPTER};
use support::{session_cookie, upload_epub, TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;
use web::reader_limits::ReaderQuotas;
use zip::CompressionMethod;

const MIB: u64 = 1024 * 1024;
const SHARE_STREAMS: usize = 2;
const SHARE_DOCUMENTS: usize = 2;
const STALL_ATTEMPTS: usize = 6;
const QUEUE_TIMEOUT: Duration = Duration::from_millis(200);

fn tiny_quotas(send_idle_timeout: Duration) -> ReaderQuotas {
    ReaderQuotas {
        archive: ReaderLimits {
            concurrent_documents: 4,
            concurrent_streams: 64,
            queue_timeout: QUEUE_TIMEOUT,
        },
        render_budget_bytes: 8 * MIB,
        render_share_bytes: SHARE_DOCUMENTS as u64 * MIB,
        streams_per_client: SHARE_STREAMS,
        send_idle_timeout,
    }
}

fn media() -> Vec<u8> {
    (0..256 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

fn reader_book(edition: &str) -> Vec<u8> {
    epub_with_extra(&[
        ("OEBPS/c2.xhtml", CompressionMethod::Deflated, SMALL_CHAPTER.as_bytes()),
        ("OEBPS/pic.png", CompressionMethod::Stored, &media()),
        ("OEBPS/edition.txt", CompressionMethod::Stored, edition.as_bytes()),
    ])
}

async fn reader_app(send_idle_timeout: Duration) -> TestApp {
    TestApp::builder()
        .file_database()
        .reader_quotas(tiny_quotas(send_idle_timeout))
        .build()
        .await
}

async fn send(router: &Router, uri: &str) -> Response {
    router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn second_session(app: &TestApp) -> String {
    let issued = app
        .state
        .login_use_case
        .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD)
        .await
        .unwrap();
    session_cookie(issued.token.as_str())
}

async fn send_as(app: &TestApp, cookie: &str, uri: &str) -> Response {
    app.anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body_of(response: Response) -> Vec<u8> {
    response.into_body().collect().await.unwrap().to_bytes().to_vec()
}

async fn stall_many(router: &Router, uri: &str) -> Vec<Response> {
    let attempts = join_all((0..STALL_ATTEMPTS).map(|_| send(router, uri))).await;
    let (held, refused): (Vec<_>, Vec<_>) = attempts.into_iter().partition(|r| r.status() == StatusCode::OK);
    assert!(
        refused.iter().all(|r| r.status() == StatusCode::SERVICE_UNAVAILABLE),
        "{uri}: {:?}",
        refused.iter().map(Response::status).collect::<Vec<_>>()
    );
    held
}

#[tokio::test]
async fn stalled_documents_from_one_session_or_grant_leave_other_readers_served() {
    let app = reader_app(Duration::from_secs(60)).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let other_file_id = upload_epub(&app, epub_with_extra(&[])).await;
    let document = format!("/api/books/{file_id}/content/OEBPS/c2.xhtml");
    let chapter = format!("/api/books/{file_id}/chapter/0");
    let granted = granted_prefix(&app, file_id).await;

    let session_held = stall_many(&app.router, &document).await;
    assert_eq!(session_held.len(), SHARE_DOCUMENTS);
    assert_eq!(send(&app.router, &chapter).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    let grant_held = stall_many(&app.anonymous_router, &format!("{granted}c2.xhtml")).await;
    assert_eq!(grant_held.len(), SHARE_DOCUMENTS);

    let other = second_session(&app).await;
    let document_for_other = send_as(&app, &other, &document).await;
    assert_eq!(document_for_other.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(document_for_other).await).unwrap().contains("small"));
    let chapter_for_other = send_as(&app, &other, &chapter).await;
    assert_eq!(chapter_for_other.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_slice(&body_of(chapter_for_other).await).unwrap();
    assert!(json["html_content"].as_str().unwrap().contains("small"));

    let other_grant = granted_prefix(&app, other_file_id).await;
    let granted_for_other = send(&app.anonymous_router, &format!("{other_grant}ch1.xhtml")).await;
    assert_eq!(granted_for_other.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(granted_for_other).await).unwrap().contains("small"));

    drop((session_held, grant_held));
    assert_eq!(send(&app.router, &chapter).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn stalled_resource_streams_from_one_session_or_grant_leave_other_readers_served() {
    let app = reader_app(Duration::from_secs(60)).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let other_file_id = upload_epub(&app, reader_book("second")).await;
    let picture = format!("/api/books/{file_id}/content/OEBPS/pic.png");
    let granted = granted_prefix(&app, file_id).await;

    let session_held = stall_many(&app.router, &picture).await;
    assert_eq!(session_held.len(), SHARE_STREAMS);
    let grant_held = stall_many(&app.anonymous_router, &format!("{granted}pic.png")).await;
    assert_eq!(grant_held.len(), SHARE_STREAMS);

    let other = second_session(&app).await;
    let picture_for_other = send_as(&app, &other, &picture).await;
    assert_eq!(picture_for_other.status(), StatusCode::OK);
    assert_eq!(body_of(picture_for_other).await, media());
    let other_grant = granted_prefix(&app, other_file_id).await;
    let granted_for_other = send(&app.anonymous_router, &format!("{other_grant}pic.png")).await;
    assert_eq!(granted_for_other.status(), StatusCode::OK);
    assert_eq!(body_of(granted_for_other).await, media());

    for held in session_held {
        assert_eq!(body_of(held).await, media());
    }
    assert_eq!(send(&app.router, &picture).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn stalled_responses_free_their_share_after_the_send_timeout() {
    let idle = Duration::from_secs(1);
    let app = reader_app(idle).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let document = format!("/api/books/{file_id}/content/OEBPS/c2.xhtml");
    let chapter = format!("/api/books/{file_id}/chapter/0");
    let picture = format!("/api/books/{file_id}/content/OEBPS/pic.png");

    let mut stalled = Vec::new();
    for uri in [&document, &chapter, &picture, &picture] {
        let response = send(&app.router, uri).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        stalled.push(response);
    }
    assert_eq!(send(&app.router, &document).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(send(&app.router, &picture).await.status(), StatusCode::SERVICE_UNAVAILABLE);

    tokio::time::sleep(idle * 3).await;

    for uri in [&document, &chapter, &picture] {
        let response = send(&app.router, uri).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = body_of(response).await;
        assert!(!body.is_empty(), "{uri}");
    }
    for response in stalled {
        assert!(response.into_body().collect().await.is_err(), "a timed-out body must end with an error");
    }
}

async fn request_status(address: std::net::SocketAddr, uri: &str) -> (TcpStream, String) {
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket
        .write_all(format!("GET {uri} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut status_line = vec![0u8; 12];
    socket.read_exact(&mut status_line).await.unwrap();
    (socket, String::from_utf8(status_line).unwrap())
}

#[tokio::test]
async fn a_client_that_stops_reading_a_tcp_response_releases_its_stream_after_the_send_timeout() {
    let idle = Duration::from_millis(500);
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(ReaderQuotas {
            streams_per_client: 1,
            ..tiny_quotas(idle)
        })
        .build()
        .await;
    let zeros = vec![0u8; 64 * MIB as usize];
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[("OEBPS/zeros.bin", CompressionMethod::Deflated, &zeros)]),
    )
    .await;
    drop(zeros);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(axum::serve(listener, app.router.clone()).into_future());
    let uri = format!("/api/books/{file_id}/content/OEBPS/zeros.bin");

    let (stalled_socket, stalled_status) = request_status(address, &uri).await;
    assert_eq!(stalled_status, "HTTP/1.1 200");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (_, while_stalled) = request_status(address, &uri).await;
    assert_eq!(while_stalled, "HTTP/1.1 503");

    tokio::time::sleep(idle * 3).await;
    let (_, after_timeout) = request_status(address, &uri).await;
    assert_eq!(after_timeout, "HTTP/1.1 200");

    drop(stalled_socket);
    server.abort();
}
