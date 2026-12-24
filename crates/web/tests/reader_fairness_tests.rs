#[allow(dead_code)]
mod support;

use axum::body::Body;
use axum::http::header::COOKIE;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use axum::Router;
use domain::UserRole;
use futures_util::future::join_all;
use http_body_util::BodyExt;
use infrastructure::reader::ReaderLimits;
use std::future::IntoFuture;
use std::time::Duration;
use support::reader_fixtures::{epub_with_extra, granted_prefix, SMALL_CHAPTER};
use support::{session_cookie, upload_epub, TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tower::ServiceExt;
use web::reader_limits::{ReaderQuotas, SendPace, RENDER_UNIT_BYTES};
use zip::CompressionMethod;

const MIB: u64 = 1024 * 1024;
const SHARE_STREAMS: usize = 2;
const SHARE_DOCUMENTS: usize = 2;
const STALL_ATTEMPTS: usize = 6;
const ACCOUNT_KEYS: usize = 4;
const OTHER_USERNAME: &str = "other_reader";
const OTHER_PASSWORD: &str = "other-reader-password";
const QUEUE_TIMEOUT: Duration = Duration::from_millis(200);

fn tiny_quotas(idle_timeout: Duration) -> ReaderQuotas {
    ReaderQuotas {
        archive: ReaderLimits {
            concurrent_documents: 4,
            concurrent_streams: 64,
            queue_timeout: QUEUE_TIMEOUT,
            ..ReaderLimits::DEFAULT
        },
        render_budget_bytes: 64 * RENDER_UNIT_BYTES,
        render_share_bytes: SHARE_DOCUMENTS as u64 * RENDER_UNIT_BYTES,
        streams_per_client: SHARE_STREAMS,
        send_pace: SendPace {
            idle_timeout,
            grace: Duration::from_secs(600),
            min_bytes_per_second: 1,
        },
        media_send_pace: SendPace {
            idle_timeout,
            grace: Duration::from_secs(600),
            min_bytes_per_second: 1,
        },
    }
}

fn media() -> Vec<u8> {
    (0..256 * 1024u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

fn reader_book(edition: &str) -> Vec<u8> {
    reader_book_with(&[(
        "OEBPS/edition.txt",
        CompressionMethod::Stored,
        edition.as_bytes(),
    )])
}

fn reader_book_with(extra: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
    let picture = media();
    let mut entries = vec![
        (
            "OEBPS/c2.xhtml",
            CompressionMethod::Deflated,
            SMALL_CHAPTER.as_bytes(),
        ),
        (
            "OEBPS/pic.png",
            CompressionMethod::Stored,
            picture.as_slice(),
        ),
    ];
    entries.extend_from_slice(extra);
    epub_with_extra(&entries)
}

async fn reader_app(idle_timeout: Duration) -> TestApp {
    TestApp::builder()
        .file_database()
        .reader_quotas(tiny_quotas(idle_timeout))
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

async fn admin_login(app: &TestApp) -> String {
    let issued = app
        .state
        .login_use_case
        .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD)
        .await
        .unwrap();
    session_cookie(issued.token.as_str())
}

async fn other_account(app: &TestApp) -> String {
    app.state
        .create_user_use_case
        .execute(OTHER_USERNAME, OTHER_PASSWORD, UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .login_use_case
        .execute(OTHER_USERNAME, OTHER_PASSWORD)
        .await
        .unwrap();
    session_cookie(issued.token.as_str())
}

async fn grant_prefix_as(app: &TestApp, cookie: &str, file_id: uuid::Uuid) -> String {
    let response = send_as(app, cookie, &format!("/api/books/{file_id}/chapter-html/0")).await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    location.trim_end_matches("ch1.xhtml").to_string()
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
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

async fn stall_many(router: &Router, uri: &str) -> Vec<Response> {
    let attempts = join_all((0..STALL_ATTEMPTS).map(|_| send(router, uri))).await;
    let (held, refused): (Vec<_>, Vec<_>) = attempts
        .into_iter()
        .partition(|r| r.status() == StatusCode::OK);
    assert!(
        refused
            .iter()
            .all(|r| r.status() == StatusCode::SERVICE_UNAVAILABLE),
        "{uri}: {:?}",
        refused.iter().map(Response::status).collect::<Vec<_>>()
    );
    held
}

#[tokio::test]
async fn stalled_documents_from_one_account_leave_other_accounts_served() {
    let app = reader_app(Duration::from_secs(60)).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let other_file_id = upload_epub(&app, epub_with_extra(&[])).await;
    let document = format!("/api/books/{file_id}/content/OEBPS/c2.xhtml");
    let chapter = format!("/api/books/{file_id}/chapter/0");
    let granted = granted_prefix(&app, file_id).await;

    let session_held = stall_many(&app.router, &document).await;
    assert_eq!(session_held.len(), SHARE_DOCUMENTS);
    assert_eq!(
        send(&app.router, &chapter).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    let grant_held = stall_many(&app.anonymous_router, &format!("{granted}c2.xhtml")).await;
    assert!(
        grant_held.is_empty(),
        "a grant shares the quota of the account that minted it"
    );

    let other = other_account(&app).await;
    let document_for_other = send_as(&app, &other, &document).await;
    assert_eq!(document_for_other.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(document_for_other).await)
        .unwrap()
        .contains("small"));
    let chapter_for_other = send_as(&app, &other, &chapter).await;
    assert_eq!(chapter_for_other.status(), StatusCode::OK);
    let json: serde_json::Value =
        serde_json::from_slice(&body_of(chapter_for_other).await).unwrap();
    assert!(json["html_content"].as_str().unwrap().contains("small"));

    let other_grant = grant_prefix_as(&app, &other, other_file_id).await;
    let granted_for_other = send(&app.anonymous_router, &format!("{other_grant}ch1.xhtml")).await;
    assert_eq!(granted_for_other.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(granted_for_other).await)
        .unwrap()
        .contains("small"));

    drop(session_held);
    assert_eq!(send(&app.router, &chapter).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn stalled_resource_streams_from_one_account_leave_other_accounts_served() {
    let app = reader_app(Duration::from_secs(60)).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let other_file_id = upload_epub(&app, reader_book("second")).await;
    let picture = format!("/api/books/{file_id}/content/OEBPS/pic.png");
    let granted = granted_prefix(&app, file_id).await;

    let session_held = stall_many(&app.router, &picture).await;
    assert_eq!(session_held.len(), SHARE_STREAMS);
    let grant_held = stall_many(&app.anonymous_router, &format!("{granted}pic.png")).await;
    assert!(
        grant_held.is_empty(),
        "a grant shares the quota of the account that minted it"
    );

    let other = other_account(&app).await;
    let picture_for_other = send_as(&app, &other, &picture).await;
    assert_eq!(picture_for_other.status(), StatusCode::OK);
    assert_eq!(body_of(picture_for_other).await, media());
    let other_grant = grant_prefix_as(&app, &other, other_file_id).await;
    let granted_for_other = send(&app.anonymous_router, &format!("{other_grant}pic.png")).await;
    assert_eq!(granted_for_other.status(), StatusCode::OK);
    assert_eq!(body_of(granted_for_other).await, media());

    for held in session_held {
        assert_eq!(body_of(held).await, media());
    }
    assert_eq!(send(&app.router, &picture).await.status(), StatusCode::OK);
}

async fn other_account_is_served(
    app: &TestApp,
    other: &str,
    file_id: uuid::Uuid,
    other_file_id: uuid::Uuid,
) {
    let document = send_as(
        app,
        other,
        &format!("/api/books/{file_id}/content/OEBPS/c2.xhtml"),
    )
    .await;
    assert_eq!(document.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(document).await)
        .unwrap()
        .contains("small"));
    let chapter = send_as(app, other, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(chapter.status(), StatusCode::OK);
    let json: serde_json::Value = serde_json::from_slice(&body_of(chapter).await).unwrap();
    assert!(json["html_content"].as_str().unwrap().contains("small"));
    let other_grant = grant_prefix_as(app, other, other_file_id).await;
    let granted = send(&app.anonymous_router, &format!("{other_grant}ch1.xhtml")).await;
    assert_eq!(granted.status(), StatusCode::OK);
    assert!(String::from_utf8(body_of(granted).await)
        .unwrap()
        .contains("small"));
}

#[tokio::test]
async fn four_logins_or_four_grants_of_one_account_cannot_starve_another_account() {
    let app = reader_app(Duration::from_secs(60)).await;
    let file_id = upload_epub(&app, reader_book("first")).await;
    let other_file_id = upload_epub(&app, epub_with_extra(&[])).await;
    let document = format!("/api/books/{file_id}/content/OEBPS/c2.xhtml");
    let other = other_account(&app).await;

    let mut logins = vec![app
        .admin_session
        .clone()
        .map(|token| session_cookie(&token))
        .unwrap()];
    for _ in 1..ACCOUNT_KEYS {
        logins.push(admin_login(&app).await);
    }
    let mut held_by_logins = Vec::new();
    for login in &logins {
        let attempts =
            join_all((0..SHARE_DOCUMENTS).map(|_| send_as(&app, login, &document))).await;
        held_by_logins.extend(
            attempts
                .into_iter()
                .filter(|r| r.status() == StatusCode::OK),
        );
    }
    assert_eq!(
        held_by_logins.len(),
        SHARE_DOCUMENTS,
        "every login of one account shares one quota"
    );
    other_account_is_served(&app, &other, file_id, other_file_id).await;
    drop(held_by_logins);

    let mut grants = Vec::new();
    for minted in 0..ACCOUNT_KEYS {
        if minted > 0 {
            tokio::time::sleep(Duration::from_millis(1100)).await;
        }
        grants.push(granted_prefix(&app, file_id).await);
    }
    grants.dedup();
    assert_eq!(
        grants.len(),
        ACCOUNT_KEYS,
        "each grant was minted in a different second"
    );
    let mut held_by_grants = Vec::new();
    for grant in &grants {
        held_by_grants.extend(stall_many(&app.anonymous_router, &format!("{grant}c2.xhtml")).await);
    }
    assert_eq!(
        held_by_grants.len(),
        SHARE_DOCUMENTS,
        "every grant of one account shares one quota"
    );
    other_account_is_served(&app, &other, file_id, other_file_id).await;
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
    assert_eq!(
        send(&app.router, &document).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        send(&app.router, &picture).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );

    tokio::time::sleep(idle * 3).await;

    for uri in [&document, &chapter, &picture] {
        let response = send(&app.router, uri).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = body_of(response).await;
        assert!(!body.is_empty(), "{uri}");
    }
    for response in stalled {
        assert!(
            response.into_body().collect().await.is_err(),
            "a timed-out body must end with an error"
        );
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

const SLOW_READ_BYTES: usize = 16 * 1024;
const SLOW_READ_INTERVAL: Duration = Duration::from_millis(100);
const SHARE_RELEASE_WINDOW: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(20)
} else {
    Duration::from_secs(8)
};

async fn read_slowly(
    address: std::net::SocketAddr,
    uri: String,
    first_status: tokio::sync::oneshot::Sender<String>,
) {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(SLOW_READ_BYTES as u32).unwrap();
    let mut stream = socket.connect(address).await.unwrap();
    stream
        .write_all(format!("GET {uri} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut buffer = vec![0u8; SLOW_READ_BYTES];
    let mut first_status = Some(first_status);
    loop {
        match stream.read(&mut buffer).await {
            Ok(0) | Err(_) => return,
            Ok(read) => {
                if let Some(sender) = first_status.take() {
                    let status_line = String::from_utf8_lossy(&buffer[..read.min(12)]).into_owned();
                    let _ = sender.send(status_line);
                }
                tokio::time::sleep(SLOW_READ_INTERVAL).await;
            }
        }
    }
}

async fn slow_reader_loses_its_share(quotas: ReaderQuotas, extra: (&str, &[u8])) {
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(quotas)
        .build()
        .await;
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[(extra.0, CompressionMethod::Deflated, extra.1)]),
    )
    .await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(axum::serve(listener, app.router.clone()).into_future());
    let uri = format!("/api/books/{file_id}/content/{}", extra.0);

    let (first_status_sender, first_status) = tokio::sync::oneshot::channel();
    let slow_reader = tokio::spawn(read_slowly(address, uri.clone(), first_status_sender));
    let holder_status = tokio::time::timeout(SHARE_RELEASE_WINDOW, first_status)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(holder_status, "HTTP/1.1 200");
    let (_, while_held) = request_status(address, &uri).await;
    assert_eq!(while_held, "HTTP/1.1 503");

    let started = std::time::Instant::now();
    let mut released_after = None;
    while started.elapsed() < SHARE_RELEASE_WINDOW {
        let (_, status) = request_status(address, &uri).await;
        if status == "HTTP/1.1 200" {
            released_after = Some(started.elapsed());
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        !slow_reader.is_finished(),
        "the slow reader was still reading its response"
    );
    assert!(
        released_after.is_some(),
        "a client reading below the minimum rate kept its share for {SHARE_RELEASE_WINDOW:?}"
    );
    slow_reader.abort();
    server.abort();
}

fn paced_quotas() -> ReaderQuotas {
    ReaderQuotas {
        archive: ReaderLimits {
            concurrent_documents: 4,
            concurrent_streams: 64,
            queue_timeout: QUEUE_TIMEOUT,
            ..ReaderLimits::DEFAULT
        },
        render_budget_bytes: 192 * MIB,
        render_share_bytes: 48 * MIB,
        streams_per_client: 1,
        send_pace: SendPace {
            idle_timeout: Duration::from_secs(60),
            grace: Duration::from_millis(500),
            min_bytes_per_second: 4 * MIB,
        },
        media_send_pace: SendPace {
            idle_timeout: Duration::from_secs(60),
            grace: Duration::from_millis(500),
            min_bytes_per_second: 4 * MIB,
        },
    }
}

#[tokio::test]
async fn a_client_reading_a_document_below_the_minimum_rate_loses_its_share() {
    let mut document = b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>".to_vec();
    document.resize(15 * MIB as usize, b'x');
    document.extend_from_slice(b"</p></body></html>");
    slow_reader_loses_its_share(
        ReaderQuotas {
            render_budget_bytes: 48 * MIB,
            ..paced_quotas()
        },
        ("OEBPS/big.xhtml", &document),
    )
    .await;
}

#[tokio::test]
async fn a_client_reading_a_stream_below_the_minimum_rate_loses_its_share() {
    let zeros = vec![0u8; 64 * MIB as usize];
    slow_reader_loses_its_share(paced_quotas(), ("OEBPS/zeros.bin", &zeros)).await;
}

#[tokio::test]
async fn held_streams_and_rendered_documents_are_charged_to_the_memory_budget() {
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(ReaderQuotas {
            render_budget_bytes: 64 * MIB,
            render_share_bytes: 16 * MIB,
            streams_per_client: 4,
            ..tiny_quotas(Duration::from_secs(60))
        })
        .build()
        .await;
    let mut document = b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>".to_vec();
    document.resize(4 * MIB as usize, b'x');
    document.extend_from_slice(b"</p></body></html>");
    let file_id = upload_epub(
        &app,
        reader_book_with(&[("OEBPS/big.xhtml", CompressionMethod::Deflated, &document)]),
    )
    .await;
    let memory = app.state.reader_gates.memory.clone();
    let idle = memory.available_bytes();
    assert_eq!(idle, 64 * MIB);

    let picture = format!("/api/books/{file_id}/content/OEBPS/pic.png");
    let streams = join_all((0..4).map(|_| send(&app.router, &picture))).await;
    assert!(streams.iter().all(|r| r.status() == StatusCode::OK));
    let per_stream = (idle - memory.available_bytes()) / 4;
    assert!(
        per_stream >= 128 * 1024,
        "a held stream is charged {per_stream} bytes"
    );
    drop(streams);
    assert_eq!(memory.available_bytes(), idle);

    let rendered = send(
        &app.router,
        &format!("/api/books/{file_id}/content/OEBPS/big.xhtml"),
    )
    .await;
    assert_eq!(rendered.status(), StatusCode::OK);
    let body_bytes: u64 = rendered.headers()["content-length"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    let held = idle - memory.available_bytes();
    assert!(
        held >= body_bytes && held < body_bytes + RENDER_UNIT_BYTES,
        "a rendered body of {body_bytes} bytes holds {held} bytes of budget"
    );
    assert_eq!(body_of(rendered).await.len() as u64, body_bytes);
    assert_eq!(memory.available_bytes(), idle);

    let chapter = send(&app.router, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(chapter.status(), StatusCode::OK);
    assert!(idle - memory.available_bytes() >= RENDER_UNIT_BYTES);
    drop(chapter);
    assert_eq!(memory.available_bytes(), idle);
}

const LINK_SCALE: u64 = 4;
const SLOW_LINK_BYTES_PER_SECOND: u64 = 400_000 / 8;
const SLOW_LINK_TICK: Duration = Duration::from_millis(50);
const SERVER_SEND_BUFFER_BYTES: u32 = 16 * 1024;

fn scaled(pace: SendPace) -> SendPace {
    SendPace {
        idle_timeout: Duration::from_secs(60),
        grace: Duration::from_millis(500),
        min_bytes_per_second: pace.min_bytes_per_second * LINK_SCALE,
    }
}

fn slow_link_quotas() -> ReaderQuotas {
    ReaderQuotas {
        send_pace: scaled(SendPace::DEFAULT),
        media_send_pace: scaled(SendPace::MEDIA),
        ..paced_quotas()
    }
}

fn spawn_with_small_send_buffer(
    router: Router,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let socket = TcpSocket::new_v4().unwrap();
    socket
        .set_send_buffer_size(SERVER_SEND_BUFFER_BYTES)
        .unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(64).unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    (address, server)
}

struct SlowRead {
    head: String,
    declared_bytes: usize,
    received_bytes: usize,
}

async fn read_over_slow_link(
    address: std::net::SocketAddr,
    uri: String,
    range: Option<&'static str>,
) -> SlowRead {
    let tick_bytes = (SLOW_LINK_BYTES_PER_SECOND * LINK_SCALE * SLOW_LINK_TICK.as_millis() as u64
        / 1000) as usize;
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(tick_bytes as u32).unwrap();
    let mut stream = socket.connect(address).await.unwrap();
    let range_line = range
        .map(|range| format!("Range: {range}\r\n"))
        .unwrap_or_default();
    stream
        .write_all(
            format!("GET {uri} HTTP/1.1\r\nHost: localhost\r\nAccept: */*\r\n{range_line}\r\n")
                .as_bytes(),
        )
        .await
        .unwrap();
    let mut received = Vec::new();
    let mut buffer = vec![0u8; tick_bytes];
    let mut body_start = None;
    let mut declared_bytes = usize::MAX;
    let started = tokio::time::Instant::now();
    let mut ticks = 0u32;
    while body_start.is_none_or(|start| received.len() - start < declared_bytes) {
        let read = match stream.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        received.extend_from_slice(&buffer[..read]);
        if body_start.is_none() {
            if let Some(end) = received.windows(4).position(|window| window == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&received[..end]).to_ascii_lowercase();
                declared_bytes = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .map(|value| value.trim().parse().unwrap())
                    .unwrap();
                body_start = Some(end + 4);
            }
        }
        ticks += 1;
        tokio::time::sleep_until(started + SLOW_LINK_TICK * ticks).await;
    }
    let start = body_start.expect("the response head arrived");
    SlowRead {
        head: String::from_utf8_lossy(&received[..start]).to_string(),
        declared_bytes,
        received_bytes: received.len() - start,
    }
}

#[tokio::test]
async fn a_media_range_read_over_a_400_kbit_link_completes() {
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(slow_link_quotas())
        .build()
        .await;
    let track = media().repeat(3);
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Audio Probe</dc:title><dc:creator>Audio Author</dc:creator><dc:identifier id="id">audio-probe</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="track" href="track.mp3" media-type="audio/mpeg"/></manifest><spine><itemref idref="ch1"/></spine></package>"#;
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[
            (
                "OEBPS/content.opf",
                CompressionMethod::Deflated,
                opf.as_bytes(),
            ),
            ("OEBPS/track.mp3", CompressionMethod::Stored, &track),
        ]),
    )
    .await;
    let (address, server) = spawn_with_small_send_buffer(app.router.clone());

    let read = read_over_slow_link(
        address,
        format!("/api/books/{file_id}/content/OEBPS/track.mp3"),
        Some("bytes=0-"),
    )
    .await;

    assert!(read.head.starts_with("HTTP/1.1 206"), "{}", read.head);
    assert!(
        read.head
            .to_ascii_lowercase()
            .contains("content-type: audio/mpeg"),
        "{}",
        read.head
    );
    assert_eq!(read.declared_bytes, track.len());
    assert_eq!(
        read.received_bytes,
        track.len(),
        "the media read was cut before its end"
    );
    server.abort();
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_document_read_over_a_400_kbit_link_still_releases_its_share() {
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(slow_link_quotas())
        .build()
        .await;
    let mut document = b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>".to_vec();
    document.resize(MIB as usize, b'x');
    document.extend_from_slice(b"</p></body></html>");
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[("OEBPS/slow.xhtml", CompressionMethod::Deflated, &document)]),
    )
    .await;
    let memory = app.state.reader_gates.memory.clone();
    let idle = memory.available_bytes();
    let (address, server) = spawn_with_small_send_buffer(app.router.clone());

    let read = read_over_slow_link(
        address,
        format!("/api/books/{file_id}/content/OEBPS/slow.xhtml"),
        None,
    )
    .await;

    assert!(read.head.starts_with("HTTP/1.1 200"), "{}", read.head);
    assert!(
        read.received_bytes < read.declared_bytes,
        "a document read below the minimum rate was sent in full ({} bytes)",
        read.received_bytes
    );
    assert_eq!(
        memory.available_bytes(),
        idle,
        "the slow document kept its share"
    );
    server.abort();
}
