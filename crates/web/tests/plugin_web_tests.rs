mod support;

use application::plugins::PluginRegistry;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::plugins::{ExternalPreprocessorPlugin, PluginManifest};
use std::sync::{Arc, Mutex};
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::security::SecurityConfig;

async fn setup_test_app() -> TestApp {
    setup_test_app_with(SecurityConfig::default()).await
}

fn sample_tagger_plugin() -> Arc<ExternalPreprocessorPlugin> {
    let manifest: PluginManifest = serde_json::from_str(
        r#"{
            "id": "sample-tagger",
            "name": "Sample Tagger",
            "version": "1.0.0",
            "description": "Adds tags to uploaded books",
            "author": "Tester",
            "type": "preprocessor",
            "formats": ["epub"],
            "entrypoint": "run.sh",
            "config_schema": {
                "fields": [
                    {
                        "name": "auto_tag",
                        "label": "Étiquetage automatique",
                        "description": "Ajoute les étiquettes au téléversement",
                        "field_type": "Boolean",
                        "required": false,
                        "default_value": true
                    },
                    {
                        "name": "extra_tags",
                        "label": "Étiquettes supplémentaires",
                        "description": "Étiquettes ajoutées à chaque livre",
                        "field_type": "StringList",
                        "required": false,
                        "default_value": []
                    },
                    {
                        "name": "tag_rules",
                        "label": "Fichier de règles",
                        "description": "Règles d'étiquetage",
                        "field_type": "File",
                        "required": false,
                        "default_value": null
                    }
                ]
            }
        }"#,
    )
    .unwrap();
    Arc::new(ExternalPreprocessorPlugin::new(
        manifest,
        std::path::PathBuf::from("sample-tagger"),
    ))
}

async fn setup_test_app_with(security: SecurityConfig) -> TestApp {
    let plugin_registry = PluginRegistry::new();
    plugin_registry
        .register_preprocessor(sample_tagger_plugin())
        .unwrap();
    TestApp::builder()
        .language("fr")
        .plugin_registry(plugin_registry)
        .security(security)
        .file_database()
        .build()
        .await
}

fn plugin_upload_request(zip_bytes: &[u8]) -> Request<Body> {
    let boundary = "---------------------------boundary123";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"plugin_file\"; filename=\"my_formatter.zip\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: application/zip\r\n\r\n");
    body.extend_from_slice(zip_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .uri("/api/plugins/upload")
        .method("POST")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn plugin_upload_is_refused_unless_explicitly_enabled() {
    let app = setup_test_app().await;
    let response = app
        .router
        .clone()
        .oneshot(plugin_upload_request(&create_test_zip()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!app.dir.path().join("plugins").join("my_formatter").exists());
}

#[tokio::test]
async fn test_plugin_config_api_lifecycle() {
    let app = setup_test_app().await;

    let list_req = Request::builder()
        .uri("/api/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let list_res = app.router.clone().oneshot(list_req).await.unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let list_bytes = list_res.into_body().collect().await.unwrap().to_bytes();
    let list_json: serde_json::Value = serde_json::from_slice(&list_bytes).unwrap();
    let plugins = list_json.as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["metadata"]["id"], "sample-tagger");

    let mut new_config = std::collections::HashMap::new();
    new_config.insert("extra_tags".to_string(), serde_json::json!(["fiction"]));
    new_config.insert("auto_tag".to_string(), serde_json::json!(true));

    let save_payload = serde_json::json!({
        "enabled": true,
        "config": new_config
    });

    let put_req = Request::builder()
        .uri("/api/plugins/sample-tagger/config")
        .method("PUT")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&save_payload).unwrap()))
        .unwrap();

    let put_res = app.router.clone().oneshot(put_req).await.unwrap();
    assert_eq!(put_res.status(), StatusCode::NO_CONTENT);

    let get_req = Request::builder()
        .uri("/api/plugins/sample-tagger/config")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let get_res = app.router.clone().oneshot(get_req).await.unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let get_bytes = get_res.into_body().collect().await.unwrap().to_bytes();
    let get_json: serde_json::Value = serde_json::from_slice(&get_bytes).unwrap();
    assert_eq!(get_json["enabled"], true);
    assert_eq!(
        get_json["config"]["values"]["extra_tags"],
        serde_json::json!(["fiction"])
    );
}

#[tokio::test]
async fn test_settings_page_ssr_rendering() {
    let app = setup_test_app().await;

    let req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(body.contains("Configuration des Plugins"));
    assert!(body.contains("Sample Tagger"));
    assert!(body.contains("Étiquetage automatique"));
    assert!(body.contains("Étiquettes supplémentaires"));
    assert!(body.contains("Fichier de règles"));
    assert!(body.contains("/api/plugins/sample-tagger/delete"));
    assert!(body.contains("Installer un plugin"));
}

async fn settings_page_body(app: &TestApp) -> String {
    let req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

#[tokio::test]
async fn settings_page_explains_that_upload_is_disabled_instead_of_showing_a_form_that_fails() {
    let app = setup_test_app().await;
    let body = settings_page_body(&app).await;
    assert!(body.contains("ALLOW_PLUGIN_UPLOAD=true"));
    assert!(!body.contains("action=\"/api/plugins/upload\""));
}

#[tokio::test]
async fn settings_page_offers_the_upload_form_when_upload_is_allowed() {
    let app = setup_test_app_with(SecurityConfig {
        allow_plugin_upload: true,
        ..SecurityConfig::default()
    })
    .await;
    let body = settings_page_body(&app).await;
    assert!(body.contains("action=\"/api/plugins/upload\""));
    assert!(!body.contains("ALLOW_PLUGIN_UPLOAD=true"));
}

fn create_test_zip() -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let mut buf = Vec::new();
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut buf));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        let manifest_json = r#"{
            "id": "my_formatter",
            "name": "Custom Formatter",
            "version": "1.2.0",
            "description": "Formats ebooks nicely",
            "author": "Tester",
            "type": "preprocessor",
            "formats": ["epub"],
            "entrypoint": "run.sh"
        }"#;

        writer.start_file("plugin.json", options).unwrap();
        writer.write_all(manifest_json.as_bytes()).unwrap();

        writer.start_file("run.sh", options).unwrap();
        writer.write_all(b"#!/bin/sh\necho UNTOUCHED\n").unwrap();

        writer.finish().unwrap();
    }
    buf
}

#[tokio::test]
async fn test_plugin_upload_and_delete_web_flow() {
    let app = setup_test_app_with(SecurityConfig {
        allow_plugin_upload: true,
        ..SecurityConfig::default()
    })
    .await;

    let upload_req = plugin_upload_request(&create_test_zip());

    let upload_res = app.router.clone().oneshot(upload_req).await.unwrap();
    assert_eq!(upload_res.status(), StatusCode::CREATED);

    let page_req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let page_res = app.router.clone().oneshot(page_req).await.unwrap();
    assert_eq!(page_res.status(), StatusCode::OK);
    let page_body = String::from_utf8(
        page_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(page_body.contains("Custom Formatter"));
    assert!(page_body.contains("/api/plugins/my_formatter/delete"));

    let delete_req = Request::builder()
        .uri("/api/plugins/my_formatter/delete")
        .method("POST")
        .header("Accept", "text/html")
        .body(Body::empty())
        .unwrap();

    let delete_res = app.router.clone().oneshot(delete_req).await.unwrap();
    assert_eq!(delete_res.status(), StatusCode::SEE_OTHER);

    let page_after_req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let page_after_res = app.router.clone().oneshot(page_after_req).await.unwrap();
    let page_after_body = String::from_utf8(
        page_after_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!page_after_body.contains("Custom Formatter"));
}

#[tokio::test]
async fn plugin_upload_stops_reading_past_its_own_size_limit() {
    let app = setup_test_app_with(SecurityConfig {
        allow_plugin_upload: true,
        ..SecurityConfig::default()
    })
    .await;
    let oversized = vec![0u8; web::routes::PLUGIN_UPLOAD_BODY_LIMIT_BYTES + 1024 * 1024];

    let response = app
        .router
        .clone()
        .oneshot(plugin_upload_request(&oversized))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let message = String::from_utf8_lossy(&body);
    assert!(
        !message.contains("Plugin archive exceeds"),
        "the route must stop reading before the installer sees the archive: {message}"
    );
}

#[derive(Default)]
struct HeaderRecordingPreprocessor {
    header_samples: Mutex<Vec<Vec<u8>>>,
}

impl domain::Plugin for HeaderRecordingPreprocessor {
    fn id(&self) -> &str {
        "header-recorder"
    }

    fn metadata(&self) -> domain::PluginMetadata {
        domain::PluginMetadata {
            id: "header-recorder".to_string(),
            name: "Header Recorder".to_string(),
            version: "1.0.0".to_string(),
            description: "Records the upload header it is shown".to_string(),
            author: "Tester".to_string(),
        }
    }

    fn config_schema(&self) -> domain::PluginConfigSchema {
        domain::PluginConfigSchema::new()
    }

    fn validate_config(&self, _config: &domain::PluginConfig) -> Result<(), domain::DomainError> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl domain::BookPreprocessorPlugin for HeaderRecordingPreprocessor {
    fn can_handle(&self, _format: domain::BookFormat, header_sample: &[u8]) -> bool {
        self.header_samples
            .lock()
            .unwrap()
            .push(header_sample.to_vec());
        false
    }

    async fn process(
        &self,
        _format: domain::BookFormat,
        _input_path: &std::path::Path,
        _output_path: &std::path::Path,
        _config: &domain::PluginConfig,
    ) -> Result<domain::BookPreprocessorResult, domain::DomainError> {
        Ok(domain::BookPreprocessorResult::Untouched)
    }
}

#[tokio::test]
async fn preprocessors_see_the_first_kilobyte_of_the_stored_upload() {
    let recorder = Arc::new(HeaderRecordingPreprocessor::default());
    let plugin_registry = PluginRegistry::new();
    plugin_registry
        .register_preprocessor(recorder.clone())
        .unwrap();
    let app = TestApp::builder()
        .plugin_registry(plugin_registry)
        .file_database()
        .build()
        .await;
    let varied_text: Vec<String> = (0..2_000u64)
        .map(|index| (index * 7_919 % 10_007).to_string())
        .collect();
    let epub = minimal_epub(
        "Header Sample",
        "Sample Author",
        &format!("<p>{}</p>", varied_text.join(" ")),
    );
    assert!(epub.len() > 1024);

    upload_epub(&app, epub.clone()).await;

    assert_eq!(
        *recorder.header_samples.lock().unwrap(),
        vec![epub[..1024].to_vec()]
    );
}

struct PanickingIdPreprocessor;

impl domain::Plugin for PanickingIdPreprocessor {
    fn id(&self) -> &str {
        panic!("plugin id lookup failed")
    }

    fn metadata(&self) -> domain::PluginMetadata {
        domain::PluginMetadata {
            id: "panicking".to_string(),
            name: "Panicking".to_string(),
            version: "1.0.0".to_string(),
            description: "Panics when asked for its id".to_string(),
            author: "Tester".to_string(),
        }
    }

    fn config_schema(&self) -> domain::PluginConfigSchema {
        domain::PluginConfigSchema::new()
    }

    fn validate_config(&self, _config: &domain::PluginConfig) -> Result<(), domain::DomainError> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl domain::BookPreprocessorPlugin for PanickingIdPreprocessor {
    fn can_handle(&self, _format: domain::BookFormat, _header_sample: &[u8]) -> bool {
        true
    }

    async fn process(
        &self,
        _format: domain::BookFormat,
        _input_path: &std::path::Path,
        _output_path: &std::path::Path,
        _config: &domain::PluginConfig,
    ) -> Result<domain::BookPreprocessorResult, domain::DomainError> {
        Ok(domain::BookPreprocessorResult::Untouched)
    }
}

async fn app_with_a_poisoned_plugin_registry() -> TestApp {
    let plugin_registry = PluginRegistry::new();
    let _ = plugin_registry.register_preprocessor(sample_tagger_plugin());
    let poisoning = plugin_registry.clone();
    let preprocessor_registration = std::thread::spawn(move || {
        let _ = poisoning.register_preprocessor(Arc::new(PanickingIdPreprocessor));
    });
    assert!(preprocessor_registration.join().is_err());
    let poisoning = plugin_registry.clone();
    let plugin_registration = std::thread::spawn(move || {
        let _ = poisoning.register(Arc::new(PanickingIdPreprocessor));
    });
    assert!(plugin_registration.join().is_err());
    TestApp::builder()
        .plugin_registry(plugin_registry)
        .file_database()
        .build()
        .await
}

#[tokio::test]
async fn a_poisoned_plugin_registry_refuses_uploads_instead_of_skipping_its_preprocessors() {
    let app = app_with_a_poisoned_plugin_registry().await;
    let epub = minimal_epub("Unprocessed", "Sample Author", "<p>Body</p>");
    let boundary = "poisoned-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"book.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let listing = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .header("Accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let listing = String::from_utf8(
        listing
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!listing.contains("Unprocessed"), "{listing}");
}

#[tokio::test]
async fn a_poisoned_plugin_registry_fails_the_plugin_list_instead_of_showing_none() {
    let app = app_with_a_poisoned_plugin_registry().await;

    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins")
                .header("Accept", "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
