mod support;

use application::{LoginAttemptPolicy, LoginThrottlePolicy};
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::header::{AUTHORIZATION, RETRY_AFTER, SET_COOKIE};
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use base64::prelude::*;
use http_body_util::BodyExt;
use std::net::SocketAddr;
use support::{TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;
use web::client_address::{ClientSignInLimit, NetworkGateways, TrustedProxies};
use web::routes::{app_router, app_service};
use web::security::SecurityConfig;

const PER_CLIENT_FAILURES: usize = 20;
const PROXY: &str = "10.0.0.2:51000";
const SECOND_PROXY: &str = "10.0.0.3";
const GATEWAY: &str = "172.18.0.1";
const GATEWAY_FAILURES: usize = 25;
const PER_USERNAME_FAILURES: usize = 5;

fn peer(raw: &str) -> SocketAddr {
    raw.parse().unwrap_or_else(|_| SocketAddr::new(raw.parse().unwrap(), 50000))
}

async fn login_from(
    router: &Router,
    username: &str,
    password: &str,
    from: &str,
    forwarded_for: &[&str],
) -> Response<Body> {
    let body = serde_json::json!({ "username": username, "password": password });
    let mut request = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header("Content-Type", "application/json")
        .extension(ConnectInfo(peer(from)));
    for line in forwarded_for {
        request = request.header("X-Forwarded-For", *line);
    }
    router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap()
}

async fn fail_from(router: &Router, from: &str, forwarded_for: &[&str], times: usize) {
    for attempt in 0..times {
        let response = login_from(router, &format!("guess-{attempt}"), "wrong", from, forwarded_for).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "failure {attempt} from {from}");
    }
}

async fn admin_status(router: &Router, from: &str, forwarded_for: &[&str]) -> StatusCode {
    login_from(router, TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD, from, forwarded_for)
        .await
        .status()
}

fn retry_after_seconds(response: &Response<Body>) -> u64 {
    response.headers()[RETRY_AFTER].to_str().unwrap().parse().unwrap()
}

async fn behind_proxies() -> TestApp {
    trusting(&format!("10.0.0.2, {SECOND_PROXY}")).await
}

#[tokio::test]
async fn one_address_guessing_across_usernames_is_locked_out_while_other_addresses_sign_in() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    fail_from(router, "198.51.100.7", &[], PER_CLIENT_FAILURES).await;

    let locked = login_from(router, TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD, "198.51.100.7", &[]).await;
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!((1..=15 * 60).contains(&retry_after_seconds(&locked)));
    assert!(locked.headers().get(SET_COOKIE).is_none());
    assert_eq!(admin_status(router, "198.51.100.8", &[]).await, StatusCode::OK);
}

#[tokio::test]
async fn the_address_lock_applies_to_the_login_form_and_to_opds_basic_auth() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    fail_from(router, "198.51.100.7", &[], PER_CLIENT_FAILURES).await;

    let form = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/login")
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Cookie", "foxing_lang=en")
                .extension(ConnectInfo(peer("198.51.100.7")))
                .body(Body::from(format!("username={TEST_ADMIN_USERNAME}&password={TEST_ADMIN_PASSWORD}")))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(form.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(retry_after_seconds(&form) > 0);
    let html = String::from_utf8(form.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("Too many failed attempts"));

    let credentials = BASE64_STANDARD.encode(format!("{TEST_ADMIN_USERNAME}:{TEST_ADMIN_PASSWORD}"));
    let opds = |from: &str| {
        Request::builder()
            .uri("/opds")
            .header(AUTHORIZATION, format!("Basic {credentials}"))
            .extension(ConnectInfo(peer(from)))
            .body(Body::empty())
            .unwrap()
    };
    let locked = router.clone().oneshot(opds("198.51.100.7")).await.unwrap();
    assert_eq!(locked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(retry_after_seconds(&locked) > 0);
    let other = router.clone().oneshot(opds("198.51.100.8")).await.unwrap();
    assert_eq!(other.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_successful_sign_in_does_not_reset_the_address_counter() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    fail_from(router, "198.51.100.7", &[], PER_CLIENT_FAILURES - 1).await;
    assert_eq!(admin_status(router, "198.51.100.7", &[]).await, StatusCode::OK);
    let last = login_from(router, "one-more", "wrong", "198.51.100.7", &[]).await;
    assert_eq!(last.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(admin_status(router, "198.51.100.7", &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn forwarded_for_is_ignored_when_no_proxy_is_trusted() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    for attempt in 0..PER_CLIENT_FAILURES {
        let spoofed = format!("203.0.113.{attempt}");
        let response = login_from(router, &format!("guess-{attempt}"), "wrong", "198.51.100.7", &[&spoofed]).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        admin_status(router, "198.51.100.7", &["203.0.113.250"]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn forwarded_for_from_a_trusted_proxy_keys_the_limit_on_the_real_client() {
    let app = behind_proxies().await;
    let router = &app.anonymous_router;
    fail_from(router, PROXY, &["203.0.113.5"], PER_CLIENT_FAILURES).await;
    assert_eq!(admin_status(router, PROXY, &["203.0.113.5"]).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(admin_status(router, PROXY, &["203.0.113.6"]).await, StatusCode::OK);
}

async fn trusting(setting: &str) -> TestApp {
    TestApp::builder()
        .security(SecurityConfig {
            trusted_proxies: TrustedProxies::parse(setting).unwrap(),
            ..SecurityConfig::default()
        })
        .build()
        .await
}

#[tokio::test]
async fn proxies_of_both_families_report_real_clients_over_either_family() {
    let app = trusting("172.31.253.10,fd0f:7c0e:5ac1:253::10").await;
    let router = &app.anonymous_router;
    let proxy_v4 = "172.31.253.10:41000";
    let proxy_v6 = "[fd0f:7c0e:5ac1:253::10]:41000";
    fail_from(router, proxy_v6, &["2001:db8:aa::7"], PER_CLIENT_FAILURES).await;
    assert_eq!(admin_status(router, proxy_v4, &["2001:db8:aa::8"]).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(admin_status(router, proxy_v6, &["2001:db8:bb::7"]).await, StatusCode::OK);
    assert_eq!(admin_status(router, proxy_v6, &["203.0.113.5"]).await, StatusCode::OK);
}

#[tokio::test]
async fn an_ipv4_mapped_trusted_range_trusts_proxies_of_that_ipv4_range() {
    let app = trusting("::ffff:10.0.0.0/104").await;
    let router = &app.anonymous_router;
    fail_from(router, "[::ffff:10.0.0.2]:51000", &["203.0.113.5"], PER_CLIENT_FAILURES / 2).await;
    fail_from(router, PROXY, &["203.0.113.5"], PER_CLIENT_FAILURES / 2).await;
    assert_eq!(admin_status(router, PROXY, &["203.0.113.5"]).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(admin_status(router, "[::ffff:10.9.9.9]:51000", &["203.0.113.6"]).await, StatusCode::OK);
}

#[tokio::test]
async fn spoofed_leftmost_forwarded_for_entries_are_ignored() {
    let app = behind_proxies().await;
    let router = &app.anonymous_router;
    for attempt in 0..PER_CLIENT_FAILURES {
        let chain = format!("192.0.2.{attempt}, 203.0.113.5");
        let response = login_from(router, &format!("guess-{attempt}"), "wrong", PROXY, &[&chain]).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(admin_status(router, PROXY, &["192.0.2.250, 203.0.113.5"]).await, StatusCode::TOO_MANY_REQUESTS);
    let through_two_hops = format!("192.0.2.251, 203.0.113.5, {SECOND_PROXY}");
    assert_eq!(admin_status(router, PROXY, &[&through_two_hops]).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        admin_status(router, PROXY, &["203.0.113.5", "192.0.2.252"]).await,
        StatusCode::OK
    );
    assert_eq!(
        admin_status(router, PROXY, &["192.0.2.253", "203.0.113.5"]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn ipv6_clients_share_one_limit_per_64_bit_prefix() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    for attempt in 0..PER_CLIENT_FAILURES {
        let from = format!("[2001:db8:1:2::{:x}]:50000", attempt + 1);
        let response = login_from(router, &format!("guess-{attempt}"), "wrong", &from, &[]).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        admin_status(router, "[2001:db8:1:2:ffff::1]:50000", &[]).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(admin_status(router, "[2001:db8:1:3::1]:50000", &[]).await, StatusCode::OK);
}

#[tokio::test]
async fn an_ipv4_mapped_peer_shares_the_limit_of_its_ipv4_address() {
    let app = TestApp::new().await;
    let router = &app.anonymous_router;
    fail_from(router, "[::ffff:198.51.100.7]:50000", &[], PER_CLIENT_FAILURES).await;
    assert_eq!(admin_status(router, "198.51.100.7", &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_full_address_table_never_evicts_live_windows_and_never_blocks_new_addresses() {
    let app = TestApp::builder()
        .security(SecurityConfig {
            login_throttle: LoginThrottlePolicy {
                per_client: LoginAttemptPolicy {
                    max_failures: 3,
                    max_tracked_keys: 2,
                    ..LoginAttemptPolicy::PER_CLIENT
                },
                ..LoginThrottlePolicy::STANDARD
            },
            ..SecurityConfig::default()
        })
        .without_admin()
        .build()
        .await;
    app.state
        .create_user_use_case
        .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD, domain::UserRole::Admin)
        .await
        .unwrap();
    let router = &app.anonymous_router;
    fail_from(router, "198.51.100.1", &[], 3).await;
    fail_from(router, "198.51.100.2", &[], 1).await;
    assert_eq!(admin_status(router, "198.51.100.1", &[]).await, StatusCode::TOO_MANY_REQUESTS);

    for attempt in 0..8 {
        let response = login_from(router, &format!("flood-{attempt}"), "wrong", "198.51.100.3", &[]).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "untracked attempt {attempt}");
    }

    assert_eq!(admin_status(router, "198.51.100.1", &[]).await, StatusCode::TOO_MANY_REQUESTS);
    fail_from(router, "198.51.100.2", &[], 2).await;
    assert_eq!(admin_status(router, "198.51.100.2", &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

async fn with_gateway(gateway: &str, trusted: &str) -> TestApp {
    TestApp::builder()
        .security(SecurityConfig {
            trusted_proxies: TrustedProxies::parse(trusted).unwrap(),
            network_gateways: NetworkGateways::new([gateway.parse().unwrap()]),
            ..SecurityConfig::default()
        })
        .build()
        .await
}

async fn lock_username_from(router: &Router, from: &str) {
    for attempt in 0..PER_USERNAME_FAILURES {
        let response = login_from(router, TEST_ADMIN_USERNAME, "wrong", from, &[]).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "username failure {attempt} from {from}");
    }
}

#[tokio::test]
async fn failures_from_the_network_gateway_never_block_it_while_a_normal_address_is_blocked() {
    let app = with_gateway(GATEWAY, "").await;
    let router = &app.anonymous_router;
    fail_from(router, GATEWAY, &[], GATEWAY_FAILURES).await;
    fail_from(router, "[::ffff:172.18.0.1]:41000", &[], GATEWAY_FAILURES).await;
    assert_eq!(admin_status(router, GATEWAY, &[]).await, StatusCode::OK);

    fail_from(router, "198.51.100.7", &[], PER_CLIENT_FAILURES).await;
    assert_eq!(admin_status(router, "198.51.100.7", &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn the_username_limit_still_applies_to_sign_ins_from_the_gateway() {
    let app = with_gateway(GATEWAY, "").await;
    let router = &app.anonymous_router;
    lock_username_from(router, GATEWAY).await;
    assert_eq!(admin_status(router, GATEWAY, &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_trusted_gateway_limits_forwarded_clients_and_only_unforwarded_requests_are_unknown() {
    let app = with_gateway(GATEWAY, GATEWAY).await;
    let router = &app.anonymous_router;
    fail_from(router, GATEWAY, &["203.0.113.5"], PER_CLIENT_FAILURES).await;
    assert_eq!(admin_status(router, GATEWAY, &["203.0.113.5"]).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(admin_status(router, GATEWAY, &["203.0.113.6"]).await, StatusCode::OK);

    fail_from(router, GATEWAY, &[], GATEWAY_FAILURES).await;
    fail_from(router, GATEWAY, &[GATEWAY], GATEWAY_FAILURES).await;
    assert_eq!(admin_status(router, GATEWAY, &[]).await, StatusCode::OK);
}

#[tokio::test]
async fn turning_the_client_limit_off_keeps_only_the_username_limit() {
    let app = TestApp::builder()
        .security(SecurityConfig {
            client_signin_limit: ClientSignInLimit::Off,
            ..SecurityConfig::default()
        })
        .build()
        .await;
    let router = &app.anonymous_router;
    fail_from(router, "198.51.100.7", &[], GATEWAY_FAILURES).await;
    assert_eq!(admin_status(router, "198.51.100.7", &[]).await, StatusCode::OK);
    lock_username_from(router, "198.51.100.7").await;
    assert_eq!(admin_status(router, "198.51.100.8", &[]).await, StatusCode::TOO_MANY_REQUESTS);
}

async fn raw_login(address: SocketAddr, username: &str, password: &str) -> String {
    let body = serde_json::json!({ "username": username, "password": password }).to_string();
    let mut socket = TcpStream::connect(address).await.unwrap();
    socket
        .write_all(
            format!(
                "POST /api/auth/login HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    response
}

#[tokio::test]
async fn the_production_service_limits_a_real_socket_client() {
    let app = TestApp::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app_service(app.state.clone())).await.unwrap() });

    for attempt in 0..PER_CLIENT_FAILURES {
        let user = format!("guess-{attempt}");
        let response = raw_login(address, &user, "wrong").await;
        assert!(response.starts_with("HTTP/1.1 401"), "{user}: {response}");
    }
    let locked = raw_login(address, TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD).await;
    assert!(locked.starts_with("HTTP/1.1 429"), "{locked}");
    assert!(locked.to_ascii_lowercase().contains("\r\nretry-after: "), "{locked}");
    server.abort();
}

#[tokio::test]
async fn a_router_served_without_connect_info_refuses_sign_in_instead_of_guessing_the_client() {
    let app = TestApp::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = app_router(app.state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let response = raw_login(address, TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD).await;
    assert!(response.starts_with("HTTP/1.1 500"), "{response}");
    server.abort();
}

#[tokio::test]
async fn the_production_service_never_blocks_a_real_socket_client_that_is_the_gateway() {
    let app = with_gateway("127.0.0.1", "").await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app_service(app.state.clone())).await.unwrap() });

    for attempt in 0..GATEWAY_FAILURES {
        let user = format!("guess-{attempt}");
        let response = raw_login(address, &user, "wrong").await;
        assert!(response.starts_with("HTTP/1.1 401"), "{user}: {response}");
    }
    let admitted = raw_login(address, TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD).await;
    assert!(admitted.starts_with("HTTP/1.1 200"), "{admitted}");
    server.abort();
}
