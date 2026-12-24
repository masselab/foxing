use crate::support::smtp_sink::SmtpSink;
use crate::support::{
    delivery_progress, finished_delivery, minimal_epub, session_cookie, upload_epub, TestApp,
};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use domain::UserRole;
use http_body_util::BodyExt;
use std::num::NonZeroU32;
use std::time::Duration;
use tower::ServiceExt;
use web::delivery_limits::DeliveryLimits;
use web::security::SecurityConfig;

const REGISTERED_DEVICE: &str = "reader@kindle.com";

async fn app_sending_to(sink: &SmtpSink, delivery: DeliveryLimits) -> (TestApp, uuid::Uuid) {
    let app = TestApp::builder()
        .smtp_delivery()
        .file_database()
        .security(SecurityConfig {
            delivery,
            ..SecurityConfig::default()
        })
        .build()
        .await;
    let smtp = format!(
        "host=127.0.0.1&port={}&username=sink-user&password=sink-pass&encryption=None&sender_email=library%40example.com&sender_name=Foxing",
        sink.port
    );
    assert_eq!(
        post(
            &app.router,
            "/settings/smtp",
            "application/x-www-form-urlencoded",
            smtp
        )
        .await,
        StatusCode::SEE_OTHER
    );
    let device =
        serde_json::json!({"name": "Reader", "email": REGISTERED_DEVICE, "kind": "kindle"});
    assert_eq!(
        post(
            &app.router,
            "/api/devices",
            "application/json",
            device.to_string()
        )
        .await,
        StatusCode::CREATED
    );
    let file_id = upload_epub(
        &app,
        minimal_epub("Harbour Lights", "Ida Bell", "<p>chapter</p>"),
    )
    .await;
    (app, file_id)
}

async fn post(router: &Router, uri: &str, content_type: &str, body: String) -> StatusCode {
    send(router, uri, content_type, body).await.status
}

struct Reply {
    status: StatusCode,
    retry_after: Option<String>,
    body: serde_json::Value,
}

async fn send(router: &Router, uri: &str, content_type: &str, body: String) -> Reply {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::ACCEPT, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    reply(response).await
}

async fn reply(response: axum::response::Response) -> Reply {
    let status = response.status();
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .map(|value| value.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        retry_after,
        body: serde_json::from_slice(&bytes).unwrap_or_default(),
    }
}

async fn finished_state(router: &Router, started: &Reply) -> serde_json::Value {
    assert_eq!(started.status, StatusCode::ACCEPTED, "{}", started.body);
    finished_delivery(router, &started.body).await
}

async fn delivered(router: &Router, file_id: uuid::Uuid, recipient: &str) -> serde_json::Value {
    let started = send_book(router, file_id, recipient).await;
    finished_state(router, &started).await
}

async fn send_book(router: &Router, file_id: uuid::Uuid, recipient: &str) -> Reply {
    send(
        router,
        &format!("/api/books/{file_id}/send-to-device"),
        "application/json",
        serde_json::json!({ "recipient_email": recipient }).to_string(),
    )
    .await
}

async fn member_router(app: &TestApp) -> Router {
    let token = app.session_of_new_user("member", UserRole::Member).await;
    let cookie = session_cookie(&token);
    app.anonymous_router
        .clone()
        .layer(axum::middleware::map_request(
            move |mut request: Request<Body>| {
                let cookie = cookie.clone();
                async move {
                    request
                        .headers_mut()
                        .insert(header::COOKIE, cookie.parse().unwrap());
                    request
                }
            },
        ))
}

#[tokio::test]
async fn a_member_cannot_send_to_an_address_that_is_not_a_registered_device() {
    let sink = SmtpSink::start().await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;
    let member = member_router(&app).await;

    let refused = send_book(&member, file_id, "anyone@example.org").await;

    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert!(sink.messages().is_empty());
}

#[tokio::test]
async fn a_member_can_send_to_a_registered_device_and_an_admin_anywhere() {
    let sink = SmtpSink::start().await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;
    let member = member_router(&app).await;

    let member_send = delivered(&member, file_id, "Reader@Kindle.com").await;
    assert_eq!(member_send["state"], "sent");
    assert_eq!(sink.messages().len(), 1);

    let admin_send = delivered(&app.router, file_id, "anyone@example.org").await;
    assert_eq!(admin_send["state"], "sent");
    assert_eq!(sink.messages().len(), 2);
}

#[tokio::test]
async fn sends_past_the_hourly_limit_are_refused_with_retry_after() {
    let sink = SmtpSink::start().await;
    let limits = DeliveryLimits {
        sends_per_hour: NonZeroU32::new(2).unwrap(),
        ..DeliveryLimits::default()
    };
    let (app, file_id) = app_sending_to(&sink, limits).await;

    for _ in 0..2 {
        assert_eq!(
            delivered(&app.router, file_id, REGISTERED_DEVICE).await["state"],
            "sent"
        );
    }
    let refused = send_book(&app.router, file_id, REGISTERED_DEVICE).await;

    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = refused
        .retry_after
        .expect("Retry-After header")
        .parse()
        .unwrap();
    assert!(retry_after >= 1, "{retry_after}");
    assert_eq!(sink.messages().len(), 2);
}

#[tokio::test]
async fn concurrent_sends_above_the_limit_wait_their_turn() {
    let sink = SmtpSink::start_answering_data_after(Duration::from_millis(300)).await;
    let limits = DeliveryLimits {
        concurrent_sends: 2,
        ..DeliveryLimits::default()
    };
    let (app, file_id) = app_sending_to(&sink, limits).await;

    let sends = (0..6).map(|_| {
        let router = app.router.clone();
        tokio::spawn(async move { delivered(&router, file_id, REGISTERED_DEVICE).await })
    });
    for send in sends {
        assert_eq!(send.await.unwrap()["state"], "sent");
    }

    assert_eq!(sink.messages().len(), 6);
    assert!(
        sink.most_open_sessions() <= 2,
        "{}",
        sink.most_open_sessions()
    );
}

#[tokio::test]
async fn a_send_still_reaches_the_e_reader_when_the_browser_leaves_the_page() {
    let sink = SmtpSink::start_answering_data_after(Duration::from_millis(500)).await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;

    let router = app.router.clone();
    let request = tokio::spawn(async move { send_book(&router, file_id, REGISTERED_DEVICE).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    request.abort();

    assert_eq!(sink.wait_for_messages(1).await.len(), 1);
}

#[tokio::test]
async fn the_send_answers_at_once_and_its_progress_shows_when_it_is_done() {
    let sink = SmtpSink::start_answering_data_after(Duration::from_millis(400)).await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;

    let started = send_book(&app.router, file_id, REGISTERED_DEVICE).await;
    assert_eq!(started.status, StatusCode::ACCEPTED);
    let delivery_id = started.body["delivery_id"].as_str().unwrap();
    assert_eq!(
        delivery_progress(&app.router, delivery_id).await.1["state"],
        "sending"
    );

    assert_eq!(finished_state(&app.router, &started).await["state"], "sent");
}

#[tokio::test]
async fn only_the_sender_can_follow_a_delivery() {
    let sink = SmtpSink::start().await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;
    let member = member_router(&app).await;

    let started = send_book(&app.router, file_id, REGISTERED_DEVICE).await;
    let delivery_id = started.body["delivery_id"].as_str().unwrap();

    assert_eq!(
        delivery_progress(&member, delivery_id).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_delivery_the_mail_server_refuses_reports_the_failure() {
    let sink = SmtpSink::start().await;
    let (app, file_id) = app_sending_to(&sink, DeliveryLimits::default()).await;
    let closed_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let unreachable = format!(
        "host=127.0.0.1&port={closed_port}&username=sink-user&password=&encryption=None&sender_email=library%40example.com&sender_name=Foxing"
    );
    assert_eq!(
        post(
            &app.router,
            "/settings/smtp",
            "application/x-www-form-urlencoded",
            unreachable
        )
        .await,
        StatusCode::SEE_OTHER
    );

    let finished = delivered(&app.router, file_id, REGISTERED_DEVICE).await;

    assert_eq!(finished["state"], "failed");
    assert_eq!(finished["status"], 502);
}
