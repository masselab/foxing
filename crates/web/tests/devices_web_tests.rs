mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use support::TestApp;
use tower::ServiceExt;

#[tokio::test]
async fn test_devices_api_and_settings_page_lifecycle() {
    let app = TestApp::builder().language("fr").build().await;

    let res_empty_page = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/devices")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_empty_page.status(), StatusCode::OK);
    let empty_html = String::from_utf8(
        res_empty_page
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(empty_html.contains("Gestion des Liseuses"));
    assert!(empty_html.contains("Aucune liseuse enregistrée"));

    let create_payload = serde_json::json!({
        "name": "Kindle Paperwhite de Camille",
        "email": "camille@kindle.com",
        "kind": "kindle"
    });
    let res_create_json = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/devices")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(create_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_create_json.status(), StatusCode::CREATED);
    let create_resp_bytes = res_create_json
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let created_dev: Value = serde_json::from_slice(&create_resp_bytes).unwrap();
    let device_id = created_dev["id"].as_str().unwrap().to_string();
    assert_eq!(created_dev["name"], "Kindle Paperwhite de Camille");
    assert_eq!(created_dev["email"], "camille@kindle.com");
    assert_eq!(created_dev["kind"], "Kindle");

    let res_list = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/devices")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_list.status(), StatusCode::OK);
    let list_bytes = res_list.into_body().collect().await.unwrap().to_bytes();
    let devices_list: Value = serde_json::from_slice(&list_bytes).unwrap();
    assert!(devices_list.is_array());
    assert_eq!(devices_list.as_array().unwrap().len(), 1);

    let form_body = "name=Kobo+Clara+HD&email=marie%40kobo.com&kind=kobo";
    let res_create_form = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/devices/form")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_create_form.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        res_create_form
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/settings/devices"
    );

    let res_page_with_devices = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/devices")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_page_with_devices.status(), StatusCode::OK);
    let page_html = String::from_utf8(
        res_page_with_devices
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(page_html.contains("Kindle Paperwhite de Camille"));
    assert!(page_html.contains("camille@kindle.com"));
    assert!(page_html.contains("Kobo Clara HD"));
    assert!(page_html.contains("marie@kobo.com"));

    let res_delete_json = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/devices/{device_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_delete_json.status(), StatusCode::NO_CONTENT);

    let res_list_after = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/devices")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list_after_bytes = res_list_after
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let devices_after: Value = serde_json::from_slice(&list_after_bytes).unwrap();
    assert_eq!(devices_after.as_array().unwrap().len(), 1);
    let remaining_id = devices_after[0]["id"].as_str().unwrap();

    let res_delete_form = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/devices/{remaining_id}/delete"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_delete_form.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        res_delete_form
            .headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/settings/devices"
    );
}

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

async fn registered_device_count(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM devices")
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn post_device_json(app: &TestApp, email: &str) -> StatusCode {
    let payload = serde_json::json!({ "name": "Reader", "email": email, "kind": "kindle" });
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/devices")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

async fn post_device_form(app: &TestApp, body: &str, language: &str) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/devices/form")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .header(header::COOKIE, format!("foxing_lang={language}"))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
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
    (status, body)
}

#[tokio::test]
async fn registering_the_same_address_twice_is_refused_with_conflict() {
    let app = TestApp::builder().file_database().build().await;

    assert_eq!(
        post_device_json(&app, "reader@kindle.com").await,
        StatusCode::CREATED
    );
    assert_eq!(
        post_device_json(&app, "Reader@Kindle.com").await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        post_device_json(&app, " reader@kindle.com ").await,
        StatusCode::CONFLICT
    );

    assert_eq!(registered_device_count(&app).await, 1);
}

#[tokio::test]
async fn duplicate_address_form_shows_a_translated_alert_and_keeps_the_input() {
    let app = TestApp::builder().file_database().build().await;
    let body = "name=Second+Reader&email=READER%40kobo.com&kind=kobo";
    assert_eq!(
        post_device_json(&app, "reader@kobo.com").await,
        StatusCode::CREATED
    );

    let (status, english) = post_device_form(&app, body, "en").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(english.contains("role=\"alert\""), "{english}");
    assert!(
        english.contains("This e-reader address is already registered"),
        "{english}"
    );
    assert!(english.contains("value=\"Second Reader\""), "{english}");
    assert!(
        english.contains("<option value=\"kobo\" selected"),
        "{english}"
    );

    let (status, french) = post_device_form(&app, body, "fr").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        french.contains("Cette adresse de liseuse est déjà enregistrée"),
        "{french}"
    );

    assert_eq!(registered_device_count(&app).await, 1);
}
