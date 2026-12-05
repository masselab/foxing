mod support;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::header::RETRY_AFTER;
use axum::http::{Request, StatusCode};
use axum::Router;
use infrastructure::auth::PASSWORD_HASH_QUEUE_TIMEOUT;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};
use support::{TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

fn flood_peer(index: usize) -> SocketAddr {
    let [_, _, high, low] = u32::try_from(index).unwrap().to_be_bytes();
    SocketAddr::from((Ipv4Addr::new(10, high, low, 1), 50000))
}

const OWNER_PEER: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(192, 0, 2, 200)), 50000);

async fn json_login(router: Router, from: SocketAddr, username: String, password: &str) -> axum::response::Response {
    let body = serde_json::json!({ "username": username, "password": password });
    router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("Content-Type", "application/json")
                .extension(ConnectInfo(from))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn real_login_during_an_unknown_username_flood_is_answered_in_bounded_time() {
    let app = TestApp::builder().without_admin().build().await;
    app.state
        .create_user_use_case
        .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD, domain::UserRole::Admin)
        .await
        .unwrap();
    let probe_started = Instant::now();
    let probe = json_login(app.anonymous_router.clone(), OWNER_PEER, "probe-unknown".to_string(), "x").await;
    assert_eq!(probe.status(), StatusCode::UNAUTHORIZED);
    let one_hash = probe_started.elapsed().max(Duration::from_millis(1));
    let queued_rounds = (PASSWORD_HASH_QUEUE_TIMEOUT.as_secs_f64() * 3.0 / one_hash.as_secs_f64()).ceil() as usize;
    let flood_size = (queued_rounds * 4).clamp(16, 2_000);

    let flood: Vec<_> = (0..flood_size)
        .map(|index| {
            let router = app.anonymous_router.clone();
            tokio::spawn(async move { json_login(router, flood_peer(index), format!("flood-{index}"), "guess").await.status() })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let started = Instant::now();
    let response = json_login(app.anonymous_router.clone(), OWNER_PEER, TEST_ADMIN_USERNAME.to_string(), TEST_ADMIN_PASSWORD).await;
    let waited = started.elapsed();

    let scheduling_slack = if cfg!(debug_assertions) { Duration::from_secs(3) } else { Duration::from_secs(1) };
    let bound = PASSWORD_HASH_QUEUE_TIMEOUT + one_hash * 2 + scheduling_slack;
    assert!(waited <= bound, "login took {waited:?} with {flood_size} queued checks (bound {bound:?})");
    match response.status() {
        StatusCode::OK => {}
        StatusCode::SERVICE_UNAVAILABLE => {
            let retry_after: u64 = response.headers()[RETRY_AFTER].to_str().unwrap().parse().unwrap();
            assert_eq!(retry_after, PASSWORD_HASH_QUEUE_TIMEOUT.as_secs());
        }
        other => panic!("unexpected status {other}"),
    }
    for task in flood {
        let status = task.await.unwrap();
        assert!(
            [StatusCode::UNAUTHORIZED, StatusCode::SERVICE_UNAVAILABLE].contains(&status),
            "{status}"
        );
    }
}
