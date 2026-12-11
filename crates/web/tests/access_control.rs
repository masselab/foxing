mod support;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use base64::prelude::*;
use domain::UserRole;
use support::{session_cookie, TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;
use web::routes::access::{
    credential_sources, policy_for, AccessPolicy, CredentialSources, ROUTE_POLICIES,
};

const SAMPLE_ID: &str = "00000000-0000-4000-8000-000000000001";

fn concrete_path(pattern: &str) -> String {
    pattern
        .split('/')
        .map(|segment| match segment {
            ":page" => "0".to_string(),
            "*path" => "OEBPS/chapter.xhtml".to_string(),
            ":grant" => "invalid-grant".to_string(),
            ":prefs" => "dark.18".to_string(),
            other if other.starts_with(':') => SAMPLE_ID.to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn request(method: &str, path: &str, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(path);
    if let Some(cookie) = cookie {
        builder = builder.header("Cookie", cookie);
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn every_non_public_route_rejects_anonymous_requests() {
    let app = TestApp::new().await;
    let mut violations = Vec::new();

    for route in ROUTE_POLICIES
        .iter()
        .filter(|r| r.policy != AccessPolicy::Public)
    {
        let path = concrete_path(route.path);
        let response = app
            .anonymous_router
            .clone()
            .oneshot(request(route.method, &path, None))
            .await
            .unwrap();
        if response.status() != StatusCode::UNAUTHORIZED {
            violations.push(format!(
                "{} {} -> {}",
                route.method,
                path,
                response.status()
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "routes answering without a session: {violations:#?}"
    );
}

#[tokio::test]
async fn admin_routes_reject_member_sessions() {
    let app = TestApp::new().await;
    app.state
        .create_user_use_case
        .execute("plain_member", "member-password", UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .login_use_case
        .execute("plain_member", "member-password")
        .await
        .unwrap();
    let cookie = session_cookie(issued.token.as_str());
    let mut violations = Vec::new();

    for route in ROUTE_POLICIES
        .iter()
        .filter(|r| r.policy == AccessPolicy::Admin)
    {
        let path = concrete_path(route.path);
        let response = app
            .anonymous_router
            .clone()
            .oneshot(request(route.method, &path, Some(&cookie)))
            .await
            .unwrap();
        if response.status() != StatusCode::FORBIDDEN {
            violations.push(format!(
                "{} {} -> {}",
                route.method,
                path,
                response.status()
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "admin routes reachable by a member: {violations:#?}"
    );
}

#[tokio::test]
async fn every_non_public_route_is_refused_while_no_account_exists() {
    let app = TestApp::builder()
        .without_admin()
        .file_database()
        .build()
        .await;
    let mut violations = Vec::new();

    for route in ROUTE_POLICIES
        .iter()
        .filter(|r| r.policy != AccessPolicy::Public)
    {
        let path = concrete_path(route.path);
        let response = app
            .anonymous_router
            .clone()
            .oneshot(request(route.method, &path, None))
            .await
            .unwrap();
        if response.status() != StatusCode::UNAUTHORIZED {
            violations.push(format!(
                "{} {} -> {}",
                route.method,
                path,
                response.status()
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "routes answering without any account: {violations:#?}"
    );
}

#[tokio::test]
async fn anonymous_register_cannot_claim_an_instance_without_accounts() {
    let app = TestApp::builder()
        .without_admin()
        .file_database()
        .build()
        .await;
    let response = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("Content-Type", "application/json")
                .body(Body::from(
                    r#"{"username":"intruder","password":"claimed-first"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(!app
        .state
        .account_directory_use_case
        .has_accounts()
        .await
        .unwrap());
}

#[test]
fn unclassified_routes_fail_closed_to_admin() {
    assert_eq!(
        policy_for(&Method::GET, "/api/not-yet-classified"),
        AccessPolicy::Admin
    );
    assert_eq!(
        policy_for(&Method::DELETE, "/api/books"),
        AccessPolicy::Admin
    );
    assert!(
        ROUTE_POLICIES.iter().any(|route| {
            route.method == "DELETE"
                && route.path == "/api/books/:id"
                && route.policy == AccessPolicy::Admin
        }),
        "DELETE /api/books/:id must be explicitly classified as Admin"
    );
    assert!(
        ROUTE_POLICIES.iter().any(|route| {
            route.method == "POST"
                && route.path == "/api/books/:id/delete"
                && route.policy == AccessPolicy::Admin
        }),
        "POST /api/books/:id/delete must be explicitly classified as Admin"
    );
    assert_eq!(
        policy_for(&Method::HEAD, "/api/books"),
        AccessPolicy::Reader
    );
}

#[test]
fn policy_table_has_no_duplicate_entries() {
    let mut seen = std::collections::HashSet::new();
    for route in ROUTE_POLICIES {
        assert!(
            seen.insert((route.method, route.path)),
            "duplicate {} {}",
            route.method,
            route.path
        );
    }
}

#[tokio::test]
async fn account_password_over_basic_only_opens_read_routes() {
    let app = TestApp::new().await;
    let basic = format!(
        "Basic {}",
        BASE64_STANDARD.encode(format!("{TEST_ADMIN_USERNAME}:{TEST_ADMIN_PASSWORD}"))
    );
    let mut violations = Vec::new();

    for route in ROUTE_POLICIES
        .iter()
        .filter(|r| r.policy != AccessPolicy::Public)
    {
        let path = concrete_path(route.path);
        let method = Method::from_bytes(route.method.as_bytes()).unwrap();
        let request = Request::builder()
            .method(method.clone())
            .uri(&path)
            .header("Authorization", &basic)
            .body(Body::empty())
            .unwrap();
        let response = app.anonymous_router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let challenges = response.headers().contains_key("www-authenticate");
        let read_route =
            credential_sources(route.policy, &method) == CredentialSources::SessionOrBasic;
        let expected = if read_route {
            status != StatusCode::UNAUTHORIZED
        } else {
            status == StatusCode::UNAUTHORIZED && !challenges
        };
        if !expected {
            violations.push(format!("{} {} -> {status}", route.method, path));
        }
    }

    assert!(
        violations.is_empty(),
        "Basic credentials honoured outside read routes, or refused on them: {violations:#?}"
    );
}

#[test]
fn basic_credentials_are_limited_to_reader_reads() {
    assert_eq!(
        credential_sources(AccessPolicy::Reader, &Method::GET),
        CredentialSources::SessionOrBasic
    );
    assert_eq!(
        credential_sources(AccessPolicy::Reader, &Method::HEAD),
        CredentialSources::SessionOrBasic
    );
    for (policy, method) in [
        (AccessPolicy::Reader, Method::POST),
        (AccessPolicy::Member, Method::GET),
        (AccessPolicy::Admin, Method::GET),
        (AccessPolicy::Public, Method::GET),
    ] {
        assert_eq!(
            credential_sources(policy, &method),
            CredentialSources::SessionOnly,
            "{policy:?} {method}"
        );
    }
}
