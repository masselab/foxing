mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::TestApp;
use tower::ServiceExt;

#[tokio::test]
async fn test_smtp_settings_page_and_api_lifecycle() {
    let test_app = TestApp::builder().language("fr").build().await;
    let app = test_app.router.clone();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/smtp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(body.contains("Configuration Email / SMTP"));
    assert!(
        body.contains("Guide d&#x27;Authentification Gmail &amp; Amazon Kindle")
            || body.contains("Guide d'Authentification")
    );
    assert!(body.contains("myaccount.google.com/apppasswords"));
    assert!(body.contains("smtp.gmail.com"));

    let api_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/settings/smtp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(api_res.status(), StatusCode::OK);
    let json: Value =
        serde_json::from_slice(&api_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(json["is_configured"], false);

    let form_body = "host=smtp.gmail.com&port=587&username=testuser%40gmail.com&password=secretpassword16&encryption=StartTls&sender_email=testuser%40gmail.com&sender_name=Foxing";
    let save_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/settings/smtp")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(save_res.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        save_res.headers().get("location").unwrap(),
        "/settings/smtp?saved=1"
    );

    let saved_page_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/smtp?saved=1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(saved_page_res.status(), StatusCode::OK);
    let saved_body = String::from_utf8(
        saved_page_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(saved_body.contains("Configuration SMTP enregistrée avec succès"));
    assert!(
        !saved_body.contains("secretpassword16"),
        "stored SMTP secret rendered into HTML"
    );

    let api_after_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/settings/smtp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(api_after_res.status(), StatusCode::OK);
    let json_after: Value = serde_json::from_slice(
        &api_after_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes(),
    )
    .unwrap();
    assert_eq!(json_after["is_configured"], true);
    assert_eq!(json_after["host"], "smtp.gmail.com");
    assert_eq!(json_after["username"], "testuser@gmail.com");
    assert_eq!(json_after["sender_email"], "testuser@gmail.com");

    let test_payload = serde_json::json!({
        "test_recipient": "kindle_user@kindle.com"
    });
    let test_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/settings/smtp/test")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&test_payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(test_res.status(), StatusCode::OK);
    let test_json: Value =
        serde_json::from_slice(&test_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(test_json["success"], true);
}

#[tokio::test]
async fn a_failed_smtp_save_keeps_the_submitted_values_except_the_password() {
    let test_app = TestApp::new().await;
    let form = "host=mail.example.org&port=2525&username=keeper&password=hunter2-secret&encryption=Tls&sender_email=not-an-address&sender_name=Desk+Library";
    let request = Request::builder()
        .method("POST")
        .uri("/settings/smtp")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(header::COOKIE, "foxing_lang=en")
        .body(Body::from(form))
        .unwrap();
    let response = test_app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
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

    for kept in [
        "value=\"mail.example.org\"",
        "value=\"2525\"",
        "value=\"keeper\"",
        "value=\"not-an-address\"",
        "value=\"Desk Library\"",
        "<option value=\"Tls\" selected",
    ] {
        assert!(page.contains(kept), "missing {kept}: {page:.6000}");
    }
    assert!(
        !page.contains("hunter2-secret"),
        "the password was echoed back"
    );
    assert!(
        page.contains("Could not save: the sender email address is not valid."),
        "{page:.6000}"
    );
}

#[tokio::test]
async fn a_failed_smtp_save_with_an_unknown_encryption_preselects_no_encryption() {
    let test_app = TestApp::new().await;
    let form = "host=mail.example.org&port=2525&username=keeper&password=hunter2-secret&encryption=Plaintext&sender_email=desk%40example.org&sender_name=Desk+Library";
    let request = Request::builder()
        .method("POST")
        .uri("/settings/smtp")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(header::COOKIE, "foxing_lang=en")
        .body(Body::from(form))
        .unwrap();
    let response = test_app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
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

    assert!(page.contains("value=\"mail.example.org\""), "{page:.6000}");
    for encryption in ["StartTls", "Tls", "None"] {
        let preselected = format!("<option value=\"{encryption}\" selected");
        assert!(
            !page.contains(&preselected),
            "{encryption} was preselected for an unknown encryption: {page:.6000}"
        );
    }
}
