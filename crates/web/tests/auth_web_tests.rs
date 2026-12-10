mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::{TestApp, TEST_ADMIN_PASSWORD, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

#[tokio::test]
async fn test_auth_full_lifecycle() {
    let test_app = TestApp::new().await;
    let app = test_app.anonymous_router.clone();

    let res_me_unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_me_unauth.status(), StatusCode::OK);
    let me_bytes = res_me_unauth
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let me_json: Value = serde_json::from_slice(&me_bytes).unwrap();
    assert_eq!(me_json["authenticated"], false);

    let reg_body = serde_json::json!({
        "username": "reader_boss",
        "password": "strongpassword123"
    });
    let res_reg = test_app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/register")
                .header("Content-Type", "application/json")
                .body(Body::from(reg_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_reg.status(), StatusCode::CREATED);
    let reg_resp_bytes = res_reg.into_body().collect().await.unwrap().to_bytes();
    let reg_json: Value = serde_json::from_slice(&reg_resp_bytes).unwrap();
    assert_eq!(reg_json["username"], "reader_boss");
    assert_eq!(reg_json["role"], "member");

    let login_body = serde_json::json!({
        "username": "reader_boss",
        "password": "wrongpassword"
    });
    let res_fail_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("Content-Type", "application/json")
                .body(Body::from(login_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_fail_login.status(), StatusCode::UNAUTHORIZED);

    let success_login_body = serde_json::json!({
        "username": "reader_boss",
        "password": "strongpassword123"
    });
    let res_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("Content-Type", "application/json")
                .body(Body::from(success_login_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_login.status(), StatusCode::OK);
    let set_cookie = res_login
        .headers()
        .get("set-cookie")
        .expect("set-cookie header")
        .to_str()
        .unwrap();
    assert!(set_cookie.starts_with("foxing_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(!set_cookie.contains("reader_boss"));
    let session_pair = set_cookie.split(';').next().unwrap().to_string();

    let res_me_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("Cookie", session_pair.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_me_auth.status(), StatusCode::OK);
    let me_auth_bytes = res_me_auth.into_body().collect().await.unwrap().to_bytes();
    let me_auth_json: Value = serde_json::from_slice(&me_auth_bytes).unwrap();
    assert_eq!(me_auth_json["authenticated"], true);
    assert_eq!(me_auth_json["user"]["username"], "reader_boss");

    let res_logout = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header("Cookie", session_pair.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_logout.status(), StatusCode::OK);
    let logout_cookie = res_logout
        .headers()
        .get("set-cookie")
        .expect("set-cookie")
        .to_str()
        .unwrap();
    assert!(logout_cookie.contains("Max-Age=0"));

    let res_me_after_logout = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("Cookie", session_pair.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let after_bytes = res_me_after_logout
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let after_json: Value = serde_json::from_slice(&after_bytes).unwrap();
    assert_eq!(after_json["authenticated"], false);
}

#[tokio::test]
async fn forged_username_cookie_is_rejected() {
    let test_app = TestApp::new().await;

    for forged_cookie in [
        "foxing_user=test_admin".to_string(),
        "foxing_session=test_admin".to_string(),
        format!("foxing_session={}", "a".repeat(64)),
    ] {
        let response = test_app
            .anonymous_router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/books/upload")
                    .header("Cookie", forged_cookie.as_str())
                    .header("Content-Type", "multipart/form-data; boundary=x")
                    .body(Body::from("--x--\r\n"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "cookie {forged_cookie}"
        );
    }
}

#[tokio::test]
async fn html_navigation_without_session_redirects_to_login() {
    let test_app = TestApp::new().await;
    let response = test_app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/smtp")
                .header("Accept", "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers().get("location").unwrap(),
        "/login?next=/settings/smtp"
    );
}

#[tokio::test]
async fn login_form_sets_session_and_redirects_to_safe_target_only() {
    let test_app = TestApp::new().await;
    for (next, expected) in [
        ("/settings", "/settings"),
        ("//evil.example", "/"),
        ("https://evil.example", "/"),
    ] {
        let body = format!(
            "username={TEST_ADMIN_USERNAME}&password={TEST_ADMIN_PASSWORD}&next={}",
            next.replace(':', "%3A").replace('/', "%2F")
        );
        let response = test_app
            .anonymous_router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers().get("location").unwrap(), expected);
        assert!(response
            .headers()
            .get("set-cookie")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("foxing_session="));
    }
}

#[tokio::test]
async fn cross_origin_post_is_rejected_even_with_valid_session() {
    let test_app = TestApp::new().await;
    let response = test_app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header("Host", "library.local:3000")
                .header("Origin", "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let same_origin = test_app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header("Host", "library.local:3000")
                .header("Origin", "http://library.local:3000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(same_origin.status(), StatusCode::OK);
}

#[test]
fn redirect_targets_reject_scheme_relative_and_control_characters() {
    use web::security::is_safe_redirect_target;
    assert!(is_safe_redirect_target("/settings/devices?tab=1"));
    for hostile in [
        "//evil.example",
        "/\\evil.example",
        "/\t/evil.example",
        "/\r\nSet-Cookie:x",
        "https://evil.example",
        "settings",
    ] {
        assert!(!is_safe_redirect_target(hostile), "accepted {hostile:?}");
    }
}

#[tokio::test]
async fn set_language_ignores_hostile_return_targets_and_rejects_unknown_codes() {
    let test_app = TestApp::new().await;
    let hostile = test_app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/set-language?lang=en&return_to=%2F%09%2Fevil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hostile.status(), StatusCode::SEE_OTHER);
    assert_eq!(hostile.headers().get("location").unwrap(), "/");

    let unknown = test_app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/set-language?lang=klingon")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn public_routes_ignore_invalid_basic_credentials() {
    let test_app = TestApp::new().await;
    let response = test_app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .header("Authorization", "Basic dGVzdF9hZG1pbjp3cm9uZw==")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn cross_site_fetch_metadata_rejects_writes() {
    let test_app = TestApp::new().await;
    let response = test_app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header("Sec-Fetch-Site", "cross-site")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn login_form_with_a_missing_field_keeps_the_next_target() {
    let test_app = TestApp::new().await;
    for body in [
        format!("password={TEST_ADMIN_PASSWORD}&next=%2Fsettings%2Fsmtp"),
        format!("username={TEST_ADMIN_USERNAME}&next=%2Fsettings%2Fsmtp"),
        "next=%2Fsettings%2Fsmtp".to_string(),
    ] {
        let response = test_app
            .anonymous_router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/login")
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .header("Accept", "text/html")
                    .header("Cookie", "foxing_lang=en")
                    .body(Body::from(body.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
        let html = String::from_utf8(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(
            html.contains("Enter both the username and the password."),
            "{body}: {html}"
        );
        assert!(
            html.contains("name=\"next\" value=\"/settings/smtp\""),
            "{body} lost the next target: {html}"
        );
    }
}
