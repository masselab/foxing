mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::{User, UserRole};
use http_body_util::BodyExt;
use md5::{Digest, Md5};
use serde_json::{json, Value};
use support::TestApp;
use tower::ServiceExt;

const READER: &str = "kosync_reader";
const READER_PASSWORD: &str = "reader-password";
const DOCUMENT: &str = "0b2d1c3f5e7a9b8c6d4e2f1a3b5c7d9e";
const KOREADER_ACCEPT: &str = "application/vnd.koreader.v1+json";

fn koreader_key(password: &str) -> String {
    format!("{:x}", Md5::digest(password.as_bytes()))
}

struct Reply {
    status: StatusCode,
    body: Value,
}

async fn send(app: &TestApp, request: Request<Body>) -> Reply {
    let response = app.anonymous_router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

fn kosync(
    method: &str,
    uri: &str,
    auth: Option<(&str, &str)>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ACCEPT, KOREADER_ACCEPT);
    if let Some((user, key)) = auth {
        builder = builder
            .header("x-auth-user", user)
            .header("x-auth-key", key);
    }
    match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn reader_with_app_password(app: &TestApp, username: &str) -> (User, String) {
    let user = app
        .state
        .create_user_use_case
        .execute(username, READER_PASSWORD, UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .manage_app_passwords_use_case
        .create(&user, "KOReader")
        .await
        .unwrap();
    (user, issued.secret.grouped())
}

fn position(progress: &str, percentage: f64, device: &str) -> Value {
    json!({
        "document": DOCUMENT,
        "progress": progress,
        "percentage": percentage,
        "device": device,
        "device_id": format!("{device}-id"),
    })
}

#[tokio::test]
async fn an_app_password_logs_koreader_in_with_or_without_dashes() {
    let app = TestApp::new().await;
    let (_, secret) = reader_with_app_password(&app, READER).await;

    for typed in [secret.clone(), secret.replace('-', "")] {
        let reply = send(
            &app,
            kosync(
                "GET",
                "/kosync/users/auth",
                Some((READER, &koreader_key(&typed))),
                None,
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{typed}");
        assert_eq!(reply.body, json!({ "authorized": "OK" }));
    }
}

#[tokio::test]
async fn koreader_is_refused_without_a_matching_app_password() {
    let app = TestApp::new().await;
    let (_, secret) = reader_with_app_password(&app, READER).await;
    let key = koreader_key(&secret);
    let account_key = koreader_key(READER_PASSWORD);

    for auth in [
        None,
        Some((READER, account_key.as_str())),
        Some(("someone_else", key.as_str())),
        Some((READER, "not-a-key")),
    ] {
        let reply = send(&app, kosync("GET", "/kosync/users/auth", auth, None)).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{auth:?}");
        assert_eq!(reply.body["code"], 2001);
    }
}

#[tokio::test]
async fn a_revoked_app_password_stops_the_sync() {
    let app = TestApp::new().await;
    let (user, secret) = reader_with_app_password(&app, READER).await;
    let id = app
        .state
        .manage_app_passwords_use_case
        .list(&user)
        .await
        .unwrap()[0]
        .id;
    app.state
        .manage_app_passwords_use_case
        .revoke(&user, id)
        .await
        .unwrap();

    let reply = send(
        &app,
        kosync(
            "GET",
            "/kosync/users/auth",
            Some((READER, &koreader_key(&secret))),
            None,
        ),
    )
    .await;

    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn registration_from_koreader_is_disabled() {
    let app = TestApp::new().await;

    let reply = send(
        &app,
        kosync(
            "POST",
            "/kosync/users/create",
            None,
            Some(json!({ "username": "newcomer", "password": koreader_key("secret") })),
        ),
    )
    .await;

    assert_eq!(reply.status, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(reply.body["code"], 2005);
    assert!(app
        .state
        .user_repo
        .get_by_username("newcomer")
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn the_healthcheck_answers_without_credentials() {
    let app = TestApp::new().await;

    let reply = send(&app, kosync("GET", "/kosync/healthcheck", None, None)).await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body, json!({ "state": "OK" }));
}

#[tokio::test]
async fn the_last_pushed_position_is_returned_to_every_device() {
    let app = TestApp::new().await;
    let (_, secret) = reader_with_app_password(&app, READER).await;
    let key = koreader_key(&secret);
    let auth = Some((READER, key.as_str()));
    let progress_uri = format!("/kosync/syncs/progress/{DOCUMENT}");

    let empty = send(&app, kosync("GET", &progress_uri, auth, None)).await;
    assert_eq!(empty.status, StatusCode::OK);
    assert_eq!(empty.body, json!({}));

    let first = send(
        &app,
        kosync(
            "PUT",
            "/kosync/syncs/progress",
            auth,
            Some(position(
                "/body/DocFragment[3]/body/p[2]/text().0",
                0.12,
                "Kobo",
            )),
        ),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(first.body["document"], DOCUMENT);
    assert!(first.body["timestamp"].as_i64().unwrap() > 0);

    let pushed = send(
        &app,
        kosync(
            "PUT",
            "/kosync/syncs/progress",
            auth,
            Some(position(
                "/body/DocFragment[9]/body/p[1]/text().4",
                0.47,
                "Phone",
            )),
        ),
    )
    .await;
    assert_eq!(pushed.status, StatusCode::OK);

    let pulled = send(&app, kosync("GET", &progress_uri, auth, None)).await;
    assert_eq!(pulled.status, StatusCode::OK);
    assert_eq!(pulled.body["document"], DOCUMENT);
    assert_eq!(
        pulled.body["progress"],
        "/body/DocFragment[9]/body/p[1]/text().4"
    );
    assert_eq!(pulled.body["percentage"], 0.47);
    assert_eq!(pulled.body["device"], "Phone");
    assert_eq!(pulled.body["device_id"], "Phone-id");
    assert_eq!(pulled.body["timestamp"], pushed.body["timestamp"]);
}

#[tokio::test]
async fn a_position_belongs_to_the_account_that_pushed_it() {
    let app = TestApp::new().await;
    let (_, owner_secret) = reader_with_app_password(&app, READER).await;
    let (_, other_secret) = reader_with_app_password(&app, "other_reader").await;
    let owner_key = koreader_key(&owner_secret);
    let other_key = koreader_key(&other_secret);

    send(
        &app,
        kosync(
            "PUT",
            "/kosync/syncs/progress",
            Some((READER, &owner_key)),
            Some(position("12", 0.3, "Kobo")),
        ),
    )
    .await;
    let reply = send(
        &app,
        kosync(
            "GET",
            &format!("/kosync/syncs/progress/{DOCUMENT}"),
            Some(("other_reader", &other_key)),
            None,
        ),
    )
    .await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body, json!({}));
}

#[tokio::test]
async fn malformed_positions_are_refused_with_koreader_error_codes() {
    let app = TestApp::new().await;
    let (_, secret) = reader_with_app_password(&app, READER).await;
    let key = koreader_key(&secret);
    let auth = Some((READER, key.as_str()));
    let mut without_document = position("12", 0.3, "Kobo");
    without_document["document"] = json!("");
    let mut unservable_document = position("12", 0.3, "Kobo");
    unservable_document["document"] = json!("../etc:passwd");
    let mut without_progress = position("12", 0.3, "Kobo");
    without_progress.as_object_mut().unwrap().remove("progress");

    for (body, code) in [
        (without_document, 2004),
        (unservable_document, 2007),
        (without_progress, 2003),
        (position("12", 1.5, "Kobo"), 2003),
        (position("12", 0.3, ""), 2003),
        (json!("not an object"), 2003),
    ] {
        let reply = send(
            &app,
            kosync("PUT", "/kosync/syncs/progress", auth, Some(body.clone())),
        )
        .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(reply.body["code"], code, "{body}");
    }
}
