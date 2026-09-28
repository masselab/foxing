mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::TestApp;
use tower::ServiceExt;

async fn setup_app() -> axum::Router {
    TestApp::new().await.router
}

#[tokio::test]
async fn test_auth_full_lifecycle() {
    let app = setup_app().await;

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
    let me_bytes = res_me_unauth.into_body().collect().await.unwrap().to_bytes();
    let me_json: Value = serde_json::from_slice(&me_bytes).unwrap();
    assert_eq!(me_json["authenticated"], false);
    assert_eq!(me_json["users_exist"], false);

    let reg_body = serde_json::json!({
        "username": "admin_boss",
        "password": "strongpassword123"
    });
    let res_reg = app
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
    assert_eq!(reg_json["username"], "admin_boss");
    assert_eq!(reg_json["role"], "admin");

    let login_body = serde_json::json!({
        "username": "admin_boss",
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
        "username": "admin_boss",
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
    assert!(set_cookie.contains("calibre_user=admin_boss"));

    let res_me_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/me")
                .header("Cookie", "calibre_user=admin_boss")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_me_auth.status(), StatusCode::OK);
    let me_auth_bytes = res_me_auth.into_body().collect().await.unwrap().to_bytes();
    let me_auth_json: Value = serde_json::from_slice(&me_auth_bytes).unwrap();
    assert_eq!(me_auth_json["authenticated"], true);
    assert_eq!(me_auth_json["user"]["username"], "admin_boss");
    assert_eq!(me_auth_json["users_exist"], true);

    let res_logout = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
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
}
