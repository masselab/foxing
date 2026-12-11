mod support;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use base64::prelude::*;
use domain::UserRole;
use std::net::SocketAddr;
use support::{session_cookie, TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;
use web::security::{SecurityConfig, SESSION_COOKIE};
use web::trusted_proxy::{TrustedProxyConfig, TrustedProxySettings};

const PROXY: &str = "192.0.2.10:41000";
const STRANGER: &str = "192.0.2.20:41000";

fn settings(cidrs: &str) -> TrustedProxySettings {
    TrustedProxySettings {
        enabled: true,
        cidrs: Some(cidrs.to_string()),
        ..TrustedProxySettings::default()
    }
}

async fn app_with(settings: TrustedProxySettings) -> TestApp {
    let trusted_proxy = TrustedProxyConfig::from_settings(settings)
        .unwrap()
        .expect("enabled");
    TestApp::builder()
        .security(SecurityConfig {
            trusted_proxy: Some(trusted_proxy),
            ..SecurityConfig::default()
        })
        .build()
        .await
}

struct Call<'a> {
    method: &'a str,
    uri: &'a str,
    peer: Option<&'a str>,
    headers: Vec<(&'a str, String)>,
}

impl<'a> Call<'a> {
    fn get(uri: &'a str) -> Self {
        Self {
            method: "GET",
            uri,
            peer: None,
            headers: Vec::new(),
        }
    }

    fn from(mut self, peer: &'a str) -> Self {
        self.peer = Some(peer);
        self
    }

    fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn request(self) -> Request<Body> {
        let mut builder = Request::builder().method(self.method).uri(self.uri);
        for (name, value) in self.headers {
            builder = builder.header(name, value);
        }
        let mut request = builder.body(Body::empty()).unwrap();
        if let Some(peer) = self.peer {
            let address: SocketAddr = peer.parse().unwrap();
            request.extensions_mut().insert(ConnectInfo(address));
        }
        request
    }
}

struct Outcome {
    status: StatusCode,
    session: Option<String>,
}

async fn call(app: &TestApp, call: Call<'_>) -> Outcome {
    let response = app
        .anonymous_router
        .clone()
        .oneshot(call.request())
        .await
        .unwrap();
    let session = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|cookie| cookie.strip_prefix(&format!("{SESSION_COOKIE}=")))
        .and_then(|rest| rest.split(';').next())
        .map(str::to_string);
    Outcome {
        status: response.status(),
        session,
    }
}

async fn role_of(app: &TestApp, username: &str) -> Option<UserRole> {
    app.state
        .user_repo
        .get_by_username(username)
        .await
        .unwrap()
        .map(|user| user.role)
}

#[test]
fn the_configuration_refuses_unsafe_or_incomplete_settings() {
    let missing = TrustedProxySettings {
        enabled: true,
        ..TrustedProxySettings::default()
    };
    assert!(TrustedProxyConfig::from_settings(missing).is_err());
    assert!(TrustedProxyConfig::from_settings(settings("0.0.0.0/0")).is_err());
    assert!(TrustedProxyConfig::from_settings(settings("::/0")).is_err());
    assert!(TrustedProxyConfig::from_settings(settings("proxy")).is_err());
    let stray = TrustedProxySettings {
        enabled: false,
        cidrs: Some("192.0.2.10".to_string()),
        ..TrustedProxySettings::default()
    };
    assert!(TrustedProxyConfig::from_settings(stray).is_err());
    let authorization = TrustedProxySettings {
        user_header: Some("Authorization".to_string()),
        ..settings("192.0.2.10")
    };
    assert!(TrustedProxyConfig::from_settings(authorization).is_err());
    assert!(
        TrustedProxyConfig::from_settings(TrustedProxySettings::default())
            .unwrap()
            .is_none()
    );
    let accepted = TrustedProxyConfig::from_settings(settings("192.0.2.10, fd00::/64"))
        .unwrap()
        .unwrap();
    assert!(accepted.trusts("192.0.2.10".parse().unwrap()));
    assert!(accepted.trusts("::ffff:192.0.2.10".parse().unwrap()));
    assert!(accepted.trusts("fd00::7".parse().unwrap()));
    assert!(!accepted.trusts("192.0.2.1".parse().unwrap()));
}

#[tokio::test]
async fn a_user_named_by_the_trusted_proxy_is_created_and_gets_a_session() {
    let app = app_with(settings("192.0.2.10/32")).await;

    let first = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("Remote-User", "alice"),
    )
    .await;

    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(role_of(&app, "alice").await, Some(UserRole::Member));
    let session = first.session.expect("a session cookie is set");
    let covers_without_header = call(
        &app,
        Call::get("/api/books").header("Cookie", session_cookie(&session)),
    )
    .await;
    assert_eq!(covers_without_header.status, StatusCode::OK);
    assert!(covers_without_header.session.is_none());
    assert!(app
        .state
        .login_use_case
        .execute("alice", "!no-password")
        .await
        .is_err());
}

#[tokio::test]
async fn the_user_header_is_ignored_from_any_other_address_or_without_a_peer() {
    let app = app_with(settings("192.0.2.10/32")).await;

    for peer in [Some(STRANGER), Some("192.0.2.1:5000"), None] {
        let mut request = Call::get("/api/books").header("Remote-User", TEST_ADMIN_USERNAME);
        if let Some(peer) = peer {
            request = request.from(peer);
        }
        let outcome = call(&app, request).await;
        assert_eq!(outcome.status, StatusCode::UNAUTHORIZED, "{peer:?}");
        assert!(outcome.session.is_none());
    }
    assert_eq!(role_of(&app, "intruder").await, None);
}

#[tokio::test]
async fn basic_credentials_take_precedence_over_the_user_header() {
    let app = app_with(settings("192.0.2.10")).await;
    let basic = BASE64_STANDARD.encode(format!("{TEST_ADMIN_USERNAME}:wrong"));

    let outcome = call(
        &app,
        Call::get("/opds")
            .from(PROXY)
            .header("Remote-User", "alice")
            .header("Authorization", format!("Basic {basic}")),
    )
    .await;

    assert_eq!(outcome.status, StatusCode::UNAUTHORIZED);
    assert_eq!(role_of(&app, "alice").await, None);
}

#[tokio::test]
async fn admin_users_and_admin_group_map_to_the_admin_role() {
    let app = app_with(TrustedProxySettings {
        admin_users: Some("dana".to_string()),
        admin_group: Some("foxing-admins".to_string()),
        ..settings("192.0.2.10")
    })
    .await;

    let named = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "dana"),
    )
    .await;
    let grouped = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "erin")
            .header("Remote-Groups", "readers,foxing-admins"),
    )
    .await;
    let reader = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "frank")
            .header("Remote-Groups", "readers"),
    )
    .await;

    assert_eq!(named.status, StatusCode::OK);
    assert_eq!(grouped.status, StatusCode::OK);
    assert_eq!(reader.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, "frank").await, Some(UserRole::Member));
}

#[tokio::test]
async fn leaving_the_admin_group_demotes_the_account_on_the_next_request() {
    let app = app_with(TrustedProxySettings {
        admin_group: Some("foxing-admins".to_string()),
        ..settings("192.0.2.10")
    })
    .await;
    let promoted = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "erin")
            .header("Remote-Groups", "foxing-admins"),
    )
    .await;
    let session = promoted.session.unwrap();

    let demoted = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "erin")
            .header("Remote-Groups", "readers")
            .header("Cookie", session_cookie(&session)),
    )
    .await;

    assert_eq!(demoted.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, "erin").await, Some(UserRole::Member));
    assert!(app
        .state
        .resolve_session_use_case
        .execute(&session)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn the_last_admin_outside_the_admin_group_keeps_one_session() {
    let app = app_with(TrustedProxySettings {
        admin_group: Some("foxing-admins".to_string()),
        ..settings("192.0.2.10")
    })
    .await;
    let first = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", TEST_ADMIN_USERNAME)
            .header("Remote-Groups", "readers"),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK);
    let session = first.session.unwrap();

    let second = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", TEST_ADMIN_USERNAME)
            .header("Remote-Groups", "readers")
            .header("Cookie", session_cookie(&session)),
    )
    .await;

    assert_eq!(second.status, StatusCode::OK);
    assert_eq!(second.session, None);
    assert_eq!(
        role_of(&app, TEST_ADMIN_USERNAME).await,
        Some(UserRole::Admin)
    );
}

#[tokio::test]
async fn the_proxy_user_replaces_a_session_of_another_account() {
    let app = app_with(settings("192.0.2.10")).await;
    let admin_session = app.admin_session.clone().unwrap();

    let outcome = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", "alice")
            .header("Cookie", session_cookie(&admin_session)),
    )
    .await;

    assert_eq!(outcome.status, StatusCode::FORBIDDEN);
    assert!(outcome.session.is_some());
    assert!(app
        .state
        .resolve_session_use_case
        .execute(&admin_session)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn a_matching_session_is_kept_without_a_new_cookie() {
    let app = app_with(settings("192.0.2.10")).await;
    let admin_session = app.admin_session.clone().unwrap();

    let outcome = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", TEST_ADMIN_USERNAME)
            .header("Cookie", session_cookie(&admin_session)),
    )
    .await;

    assert_eq!(outcome.status, StatusCode::OK);
    assert!(outcome.session.is_none());
}

#[tokio::test]
async fn an_existing_local_account_keeps_its_password_and_role() {
    let app = app_with(settings("192.0.2.10")).await;

    let outcome = call(
        &app,
        Call::get("/settings")
            .from(PROXY)
            .header("Remote-User", TEST_ADMIN_USERNAME),
    )
    .await;

    assert_eq!(outcome.status, StatusCode::OK);
    assert!(app
        .state
        .login_use_case
        .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD)
        .await
        .is_ok());
}

#[tokio::test]
async fn unusable_proxy_identities_are_refused() {
    let app = app_with(settings("192.0.2.10")).await;

    let dotted = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("Remote-User", "bob_example.com"),
    )
    .await;
    let doubled = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("Remote-User", "alice")
            .header("Remote-User", "dana"),
    )
    .await;
    let blank = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("Remote-User", "  "),
    )
    .await;

    assert_eq!(dotted.status, StatusCode::FORBIDDEN);
    assert_eq!(doubled.status, StatusCode::FORBIDDEN);
    assert_eq!(blank.status, StatusCode::FORBIDDEN);
    assert_eq!(role_of(&app, "bob_example.com").await, None);
}

#[tokio::test]
async fn public_routes_ignore_the_user_header() {
    let app = app_with(settings("192.0.2.10")).await;

    let outcome = call(
        &app,
        Call::get("/login")
            .from(PROXY)
            .header("Remote-User", "alice"),
    )
    .await;

    assert_eq!(outcome.status, StatusCode::OK);
    assert!(outcome.session.is_none());
    assert_eq!(role_of(&app, "alice").await, None);
}

#[tokio::test]
async fn a_custom_user_header_replaces_remote_user() {
    let app = app_with(TrustedProxySettings {
        user_header: Some("X-Auth-User".to_string()),
        ..settings("192.0.2.10")
    })
    .await;

    let ignored = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("Remote-User", "alice"),
    )
    .await;
    let used = call(
        &app,
        Call::get("/api/books")
            .from(PROXY)
            .header("X-Auth-User", "alice"),
    )
    .await;

    assert_eq!(ignored.status, StatusCode::UNAUTHORIZED);
    assert_eq!(used.status, StatusCode::OK);
}
