mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use base64::prelude::*;
use domain::UserRole;
use http_body_util::BodyExt;
use support::{session_cookie, TestApp, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

const MEMBER: &str = "reader_member";
const MEMBER_PASSWORD: &str = "member-password";

struct Reply {
    status: StatusCode,
    location: Option<String>,
    cache_control: Option<String>,
    body: String,
}

async fn send(router: &Router, request: Request<Body>) -> Reply {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let header_value = |name| {
        response
            .headers()
            .get(name)
            .map(|value: &header::HeaderValue| value.to_str().unwrap().to_string())
    };
    let location = header_value(header::LOCATION);
    let cache_control = header_value(header::CACHE_CONTROL);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        location,
        cache_control,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn get_with_session(uri: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::COOKIE, session_cookie(token))
        .body(Body::empty())
        .unwrap()
}

fn get_with_basic(uri: &str, username: &str, password: &str) -> Request<Body> {
    let encoded = BASE64_STANDARD.encode(format!("{username}:{password}"));
    Request::builder()
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Basic {encoded}"))
        .body(Body::empty())
        .unwrap()
}

fn post_form(uri: &str, token: &str, form: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "text/html")
        .header(header::COOKIE, session_cookie(token))
        .body(Body::from(form.to_string()))
        .unwrap()
}

async fn member_session(app: &TestApp) -> String {
    app.state
        .create_user_use_case
        .execute(MEMBER, MEMBER_PASSWORD, UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .login_use_case
        .execute(MEMBER, MEMBER_PASSWORD)
        .await
        .unwrap();
    issued.token.as_str().to_string()
}

fn issued_secret(body: &str) -> String {
    let start = body
        .find("<code class=\"app-password-secret\">")
        .expect("the new app password is shown")
        + "<code class=\"app-password-secret\">".len();
    let end = body[start..].find("</code>").unwrap() + start;
    body[start..end].to_string()
}

async fn create(app: &TestApp, token: &str, label: &str) -> String {
    let reply = send(
        &app.anonymous_router,
        post_form("/account/app-passwords", token, &format!("label={label}")),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.cache_control.as_deref(), Some("no-store"));
    issued_secret(&reply.body)
}

async fn opds_status(app: &TestApp, username: &str, password: &str) -> StatusCode {
    send(
        &app.anonymous_router,
        get_with_basic("/opds", username, password),
    )
    .await
    .status
}

#[tokio::test]
async fn an_app_password_opens_the_opds_catalog_with_or_without_dashes() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;

    let secret = create(&app, &token, "Kobo+salon").await;

    assert_eq!(secret.len(), 29);
    assert_eq!(secret.matches('-').count(), 5);
    assert_eq!(opds_status(&app, MEMBER, &secret).await, StatusCode::OK);
    let compact = secret.replace('-', "").to_uppercase();
    assert_eq!(opds_status(&app, MEMBER, &compact).await, StatusCode::OK);
}

#[tokio::test]
async fn the_account_page_lists_app_passwords_without_their_secret() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "KOReader").await;
    opds_status(&app, MEMBER, &secret).await;

    let page = send(&app.anonymous_router, get_with_session("/account", &token)).await;

    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("KOReader"));
    assert!(!page.body.contains(&secret));
    assert!(!page.body.contains("Jamais utilisé"));
}

#[tokio::test]
async fn an_app_password_is_tied_to_its_owner_name() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "Panels").await;

    assert_eq!(
        opds_status(&app, TEST_ADMIN_USERNAME, &secret).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn an_app_password_never_opens_account_or_admin_routes() {
    let app = TestApp::new().await;
    let admin_token = app.admin_session.clone().unwrap();
    let secret = create(&app, &admin_token, "Tablette").await;

    for uri in ["/settings", "/settings/users", "/account", "/api/devices"] {
        let reply = send(
            &app.anonymous_router,
            get_with_basic(uri, TEST_ADMIN_USERNAME, &secret),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    assert_eq!(
        opds_status(&app, TEST_ADMIN_USERNAME, &secret).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_revoked_app_password_stops_working() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "Moon+").await;
    let id = app
        .state
        .manage_app_passwords_use_case
        .list(
            &app.state
                .user_repo
                .get_by_username(MEMBER)
                .await
                .unwrap()
                .unwrap(),
        )
        .await
        .unwrap()[0]
        .id;

    let reply = send(
        &app.anonymous_router,
        post_form(&format!("/account/app-passwords/{id}/delete"), &token, ""),
    )
    .await;

    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(
        reply.location.as_deref(),
        Some("/account?status=app-password-revoked#app-passwords")
    );
    assert_eq!(
        opds_status(&app, MEMBER, &secret).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn nobody_can_revoke_another_account_app_password() {
    let app = TestApp::new().await;
    let member_token = member_session(&app).await;
    let secret = create(&app, &member_token, "Liseuse").await;
    let id = app
        .state
        .manage_app_passwords_use_case
        .list(
            &app.state
                .user_repo
                .get_by_username(MEMBER)
                .await
                .unwrap()
                .unwrap(),
        )
        .await
        .unwrap()[0]
        .id;
    let admin_token = app.admin_session.clone().unwrap();

    let reply = send(
        &app.anonymous_router,
        post_form(
            &format!("/account/app-passwords/{id}/delete"),
            &admin_token,
            "",
        ),
    )
    .await;

    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(opds_status(&app, MEMBER, &secret).await, StatusCode::OK);
}

#[tokio::test]
async fn an_app_password_keeps_working_while_the_account_password_is_locked() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "KOReader").await;

    for _ in 0..6 {
        opds_status(&app, MEMBER, "wrong-password").await;
    }

    assert_eq!(
        opds_status(&app, MEMBER, MEMBER_PASSWORD).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(opds_status(&app, MEMBER, &secret).await, StatusCode::OK);
}

#[tokio::test]
async fn creating_an_app_password_refuses_blank_names_and_past_the_limit() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;

    let blank = send(
        &app.anonymous_router,
        post_form("/account/app-passwords", &token, "label=+++"),
    )
    .await;
    assert_eq!(blank.status, StatusCode::BAD_REQUEST);
    assert!(blank.body.contains("aria-invalid=\"true\""));

    for index in 0..20 {
        create(&app, &token, &format!("device-{index}")).await;
    }
    let over = send(
        &app.anonymous_router,
        post_form("/account/app-passwords", &token, "label=one-more"),
    )
    .await;
    assert_eq!(over.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn deleting_an_account_revokes_its_app_passwords() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "KOReader").await;
    let member = app
        .state
        .user_repo
        .get_by_username(MEMBER)
        .await
        .unwrap()
        .unwrap();
    let admin_token = app.admin_session.clone().unwrap();

    let reply = send(
        &app.anonymous_router,
        post_form(
            &format!("/settings/users/{}/delete", member.id),
            &admin_token,
            "",
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);

    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app_passwords")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(
        opds_status(&app, MEMBER, &secret).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn an_admin_password_reset_revokes_the_account_app_passwords() {
    let app = TestApp::new().await;
    let token = member_session(&app).await;
    let secret = create(&app, &token, "KOReader").await;
    let member = app
        .state
        .user_repo
        .get_by_username(MEMBER)
        .await
        .unwrap()
        .unwrap();
    let admin_token = app.admin_session.clone().unwrap();

    let reply = send(
        &app.anonymous_router,
        post_form(
            &format!("/settings/users/{}/password", member.id),
            &admin_token,
            "password=nouveau-2026",
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);

    assert_eq!(
        opds_status(&app, MEMBER, &secret).await,
        StatusCode::UNAUTHORIZED
    );
}
