mod support;

use application::plugins::PluginRegistry;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use infrastructure::plugins::{ExternalPreprocessorPlugin, PluginManifest};
use serde_json::{json, Value};
use std::sync::Arc;
use support::TestApp;
use tower::ServiceExt;

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
const CONFIG_URI: &str = "/api/plugins/every-field/config";

fn every_field_plugin() -> Arc<ExternalPreprocessorPlugin> {
    let manifest: PluginManifest = serde_json::from_value(json!({
        "id": "every-field",
        "name": "Every Field",
        "version": "1.0.0",
        "description": "Has one field of each type",
        "author": "Tester",
        "type": "preprocessor",
        "formats": ["epub"],
        "entrypoint": "run.sh",
        "config_schema": {
            "fields": [
                {"name": "flag", "label": "Flag", "description": "", "field_type": "Boolean", "required": false, "default_value": true},
                {"name": "token", "label": "Token", "description": "", "field_type": "Secret", "required": false, "default_value": null},
                {"name": "items", "label": "Items", "description": "", "field_type": "StringList", "required": false, "default_value": []},
                {"name": "rules", "label": "Rules", "description": "", "field_type": "File", "required": false, "default_value": null},
                {"name": "label", "label": "Label", "description": "", "field_type": "Text", "required": false, "default_value": null},
                {"name": "limit", "label": "Limit", "description": "", "field_type": "Number", "required": false, "default_value": null}
            ]
        }
    }))
    .unwrap();
    Arc::new(ExternalPreprocessorPlugin::new(
        manifest,
        std::path::PathBuf::from("every-field"),
    ))
}

async fn app_with_stored_config() -> TestApp {
    let registry = PluginRegistry::new();
    registry
        .register_preprocessor(every_field_plugin())
        .unwrap();
    let app = TestApp::builder()
        .plugin_registry(registry)
        .file_database()
        .build()
        .await;
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(CONFIG_URI)
                .method("PUT")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"enabled": true, "config": stored_config()}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    app
}

fn stored_config() -> Value {
    json!({
        "flag": false,
        "token": "s3cr3t-token",
        "items": ["alpha", "beta"],
        "rules": "rule one\nrule two",
        "label": "My label",
        "limit": 42.5
    })
}

async fn stored_values(app: &TestApp) -> Value {
    let stored: String =
        sqlx::query_scalar("SELECT config_json FROM plugin_configs WHERE plugin_id = ?")
            .bind("every-field")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let config: Value = serde_json::from_str(&stored).unwrap();
    config.get("values").cloned().unwrap_or(config)
}

async fn post_form(app: &TestApp, fields: &[(&str, &str)]) -> StatusCode {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish();
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .uri(CONFIG_URI)
                .method("POST")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

fn unchanged_form() -> Vec<(&'static str, &'static str)> {
    vec![
        ("enabled", "on"),
        ("token", ""),
        ("items", "alpha\r\nbeta"),
        ("rules", "rule one\r\nrule two"),
        ("label", "My label"),
        ("limit", "42.5"),
    ]
}

fn card_of(page: &str) -> &str {
    let start = page.find("data-plugin-id=\"every-field\"").unwrap();
    &page[start..]
}

#[tokio::test]
async fn the_settings_page_shows_the_stored_configuration_without_the_secret() {
    let app = app_with_stored_config().await;

    let (status, page) = app.get_text("/settings/plugins").await;

    assert_eq!(status, StatusCode::OK);
    let card = card_of(&page);
    let flag = &card[card.find("id=\"every-field_flag\"").unwrap()..];
    let flag = &flag[..flag.find('>').unwrap()];
    assert!(!flag.contains("checked"), "{flag}");
    assert!(card.contains(">alpha\nbeta</textarea>"), "{card}");
    assert!(card.contains(">rule one\nrule two</textarea>"), "{card}");
    assert!(card.contains("value=\"My label\""), "{card}");
    assert!(card.contains("value=\"42.5\""), "{card}");
    assert!(card.contains("data-secret-set=\"true\""), "{card}");
    assert!(card.contains("name=\"token__clear\""), "{card}");
    assert!(!page.contains("s3cr3t-token"));
}

#[tokio::test]
async fn saving_the_form_unchanged_keeps_the_stored_configuration() {
    let app = app_with_stored_config().await;

    let status = post_form(&app, &unchanged_form()).await;

    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(stored_values(&app).await, stored_config());
}

#[tokio::test]
async fn a_checkbox_is_stored_as_a_boolean_whether_it_is_checked_or_left_out() {
    let app = app_with_stored_config().await;

    let mut checked = unchanged_form();
    checked.push(("flag", "on"));
    assert_eq!(post_form(&app, &checked).await, StatusCode::SEE_OTHER);
    assert_eq!(stored_values(&app).await["flag"], json!(true));

    assert_eq!(
        post_form(&app, &unchanged_form()).await,
        StatusCode::SEE_OTHER
    );
    assert_eq!(stored_values(&app).await["flag"], json!(false));
}

#[tokio::test]
async fn a_one_line_numeric_list_is_stored_as_a_list_of_strings() {
    let app = app_with_stored_config().await;
    let mut form = unchanged_form();
    form[2] = ("items", "123456");

    assert_eq!(post_form(&app, &form).await, StatusCode::SEE_OTHER);

    assert_eq!(stored_values(&app).await["items"], json!(["123456"]));
}

#[tokio::test]
async fn a_new_secret_replaces_the_stored_one_and_clearing_removes_it() {
    let app = app_with_stored_config().await;
    let mut form = unchanged_form();
    form[1] = ("token", "new-token");
    assert_eq!(post_form(&app, &form).await, StatusCode::SEE_OTHER);
    assert_eq!(stored_values(&app).await["token"], json!("new-token"));

    let mut form = unchanged_form();
    form.push(("token__clear", "on"));
    assert_eq!(post_form(&app, &form).await, StatusCode::SEE_OTHER);
    assert!(stored_values(&app).await.get("token").is_none());
}

#[tokio::test]
async fn empty_optional_fields_are_removed_instead_of_stored_as_empty_text() {
    let app = app_with_stored_config().await;

    let form = [
        ("enabled", "on"),
        ("token", ""),
        ("items", ""),
        ("rules", ""),
        ("label", "  "),
        ("limit", ""),
    ];
    assert_eq!(post_form(&app, &form).await, StatusCode::SEE_OTHER);

    assert_eq!(
        stored_values(&app).await,
        json!({"flag": false, "token": "s3cr3t-token"})
    );
}

#[tokio::test]
async fn a_number_field_that_is_not_a_number_is_refused_and_nothing_changes() {
    let app = app_with_stored_config().await;
    let mut form = unchanged_form();
    form[5] = ("limit", "forty");
    form[4] = ("label", "Changed");

    assert_eq!(post_form(&app, &form).await, StatusCode::BAD_REQUEST);

    assert_eq!(stored_values(&app).await, stored_config());
}
