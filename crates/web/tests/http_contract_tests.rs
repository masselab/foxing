mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::{TestApp, TEST_ADMIN_USERNAME};
use tower::ServiceExt;

async fn send(app: &TestApp, request: Request<Body>) -> (StatusCode, String, String) {
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    (status, content_type, body)
}

fn json_post(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn error_of(body: &str) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or_else(|_| panic!("not JSON: {body}"));
    parsed["error"]
        .as_str()
        .unwrap_or_else(|| panic!("no error field: {body}"))
        .to_string()
}

#[tokio::test]
async fn unknown_device_kind_is_rejected_instead_of_saved_as_generic() {
    let app = TestApp::new().await;
    let (status, _, body) = send(
        &app,
        json_post(
            "/api/devices",
            r#"{"name":"Palm","email":"palm@pilot.com","kind":"palmpilot"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(error_of(&body).contains("palmpilot"));
    assert!(app
        .state
        .list_devices_use_case
        .execute()
        .await
        .unwrap()
        .is_empty());

    let (status, _, body) = send(
        &app,
        json_post(
            "/api/devices",
            r#"{"name":"Other","email":"other@reader.com","kind":"generic"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[tokio::test]
async fn duplicate_username_is_a_conflict() {
    let app = TestApp::new().await;
    let payload =
        format!(r#"{{"username":"{TEST_ADMIN_USERNAME}","password":"another-password"}}"#);
    let (status, _, body) = send(&app, json_post("/api/auth/register", &payload)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(error_of(&body), "Username already taken");
}

fn assert_json_error(status: StatusCode, content_type: &str, body: &str, expected: StatusCode) {
    assert_eq!(status, expected, "{body}");
    assert!(
        content_type.starts_with("application/json"),
        "{content_type}: {body}"
    );
    assert!(!error_of(body).is_empty());
}

#[tokio::test]
async fn framework_rejections_use_the_json_error_shape_and_400() {
    let app = TestApp::new().await;

    let (status, content_type, body) = send(&app, json_post("/api/auth/login", "{bad")).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let (status, content_type, body) =
        send(&app, json_post("/api/auth/login", r#"{"username":"a"}"#)).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let (status, content_type, body) = send(
        &app,
        json_post(
            "/api/auth/register",
            r#"{"username":"someone","password":"long-enough","role":"god"}"#,
        ),
    )
    .await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let wrong_type = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("username=a"))
        .unwrap();
    let (status, content_type, body) = send(&app, wrong_type).await;
    assert_json_error(
        status,
        &content_type,
        &body,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
    );

    let bad_query = Request::builder()
        .uri("/api/books?page=abc")
        .body(Body::empty())
        .unwrap();
    let (status, content_type, body) = send(&app, bad_query).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let bad_uuid = Request::builder()
        .method("PATCH")
        .uri("/api/books/zzz")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"title":"t","authors":"a"}"#))
        .unwrap();
    let (status, content_type, body) = send(&app, bad_uuid).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let no_boundary = Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let (status, content_type, body) = send(&app, no_boundary).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);

    let bad_form = Request::builder()
        .method("POST")
        .uri("/api/devices/form")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("email=x%40y.co"))
        .unwrap();
    let (status, content_type, body) = send(&app, bad_form).await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn auth_menu_server_render_shows_the_signed_in_user() {
    let app = TestApp::builder().language("fr").build().await;
    let (status, _, page) = send(
        &app,
        Request::builder().uri("/").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let label_start = page
        .find("id=\"auth-btn-label\"")
        .expect("auth label rendered");
    let label = &page[label_start..label_start + 80];
    assert!(label.contains(TEST_ADMIN_USERNAME), "{label}");
    let button_start = page
        .find("id=\"global-auth-btn\"")
        .expect("auth button rendered");
    let button = &page[button_start..label_start];
    let account_name = format!("aria-label=\"Compte : {TEST_ADMIN_USERNAME}\"");
    assert!(button.contains(&account_name), "{button}");
    assert!(
        button.contains(&format!("title=\"Compte : {TEST_ADMIN_USERNAME}\"")),
        "{button}"
    );
    assert!(page.contains("id=\"auth-logged-in-view\""));
    let logged_in = page.find("id=\"auth-logged-in-view\"").unwrap();
    assert!(
        !page[logged_in..logged_in + 200].contains("display: none"),
        "{}",
        &page[logged_in..logged_in + 200]
    );
}

#[tokio::test]
async fn auth_menu_server_render_stays_signed_out_without_a_session() {
    let app = TestApp::builder().language("fr").build().await;
    let response = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/does-not-exist")
                .header(header::ACCEPT, "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let page = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    let label_start = page
        .find("id=\"auth-btn-label\"")
        .expect("auth label rendered");
    assert!(!page[label_start..label_start + 80].contains(TEST_ADMIN_USERNAME));
    let button_start = page
        .find("id=\"global-auth-btn\"")
        .expect("auth button rendered");
    let button = &page[button_start..label_start];
    assert!(button.contains("aria-label=\"Connexion\""), "{button}");
    assert!(!button.contains("Compte"), "{button}");
}

#[tokio::test]
async fn device_without_a_kind_is_rejected_instead_of_saved_as_generic() {
    let app = TestApp::new().await;
    let (status, content_type, body) = send(
        &app,
        json_post(
            "/api/devices",
            r#"{"name":"No Kind","email":"nokind@reader.com"}"#,
        ),
    )
    .await;
    assert_json_error(status, &content_type, &body, StatusCode::BAD_REQUEST);
    assert!(error_of(&body).contains("kind"), "{body}");
    assert!(app
        .state
        .list_devices_use_case
        .execute()
        .await
        .unwrap()
        .is_empty());

    let (_, _, page) = send(
        &app,
        Request::builder()
            .uri("/settings/devices")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(
        page.contains("<select id=\"dev-kind\" name=\"kind\""),
        "the browser form must always send a kind"
    );
}
