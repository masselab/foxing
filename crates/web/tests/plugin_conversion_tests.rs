mod support;

use application::plugins::PluginRegistry;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::plugins::discover_external_plugins;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::{minimal_epub, TestApp};
use tower::ServiceExt;

const SCANNED_PDF: &[u8] =
    b"%PDF-1.7\n1 0 obj << /Type /Catalog >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n";

fn install_converter(plugins_dir: &Path, manifest_fields: &str) {
    let plugin_dir = plugins_dir.join("scan-converter");
    fs::create_dir_all(&plugin_dir).unwrap();
    fs::write(
        plugin_dir.join("book.epub"),
        minimal_epub(
            "Le Moulin",
            "Céline Moreau",
            "<html><body><p>Le vieux meunier</p></body></html>",
        ),
    )
    .unwrap();
    let script = plugin_dir.join("run.sh");
    fs::write(
        &script,
        "#!/bin/sh\nset -e\ncp \"$FOXING_PLUGIN_DIR/book.epub\" \"$3\"\n",
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        plugin_dir.join("plugin.json"),
        format!(
            r#"{{"id": "scan-converter", "name": "Scan converter", "version": "0.1.0", "description": "Turns scans into EPUB", "author": "Tester", "type": "preprocessor", "formats": ["pdf"], "entrypoint": "run.sh"{manifest_fields}}}"#
        ),
    )
    .unwrap();
}

async fn app_with_plugins_from(plugins_dir: &Path) -> TestApp {
    let registry = PluginRegistry::new();
    for plugin in discover_external_plugins(plugins_dir).unwrap() {
        registry.register_preprocessor(plugin).unwrap();
    }
    TestApp::builder()
        .plugin_registry(registry)
        .file_database()
        .build()
        .await
}

async fn upload_pdf(app: &TestApp, pdf: &[u8]) -> (StatusCode, serde_json::Value) {
    let boundary = "scan-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    body.extend_from_slice(pdf);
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
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

async fn download(app: &TestApp, file_id: &str) -> (StatusCode, Vec<u8>) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/books/{file_id}/download"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    (
        status,
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
}

#[tokio::test]
async fn uploaded_pdf_is_stored_as_the_epub_its_converter_wrote() {
    let plugins = tempfile::tempdir().unwrap();
    install_converter(plugins.path(), r#", "output_format": "epub""#);
    let app = app_with_plugins_from(plugins.path()).await;

    let (status, summary) = upload_pdf(&app, SCANNED_PDF).await;

    assert_eq!(status, StatusCode::CREATED, "{summary}");
    assert_eq!(summary["title"], "Le Moulin");
    assert_eq!(
        summary["contributors"][0]["author"]["name"],
        "Céline Moreau"
    );
    assert_eq!(summary["formats"], serde_json::json!(["Epub"]));
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT format, file_path FROM book_files")
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "epub");
    assert!(rows[0].1.ends_with(".epub"), "{}", rows[0].1);
    let (status, bytes) = download(&app, summary["file_ids"][0].as_str().unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        bytes,
        fs::read(plugins.path().join("scan-converter").join("book.epub")).unwrap()
    );
    let leftovers: Vec<_> = fs::read_dir(app.dir.path().join("tmp"))
        .map(|dir| dir.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn converter_without_output_format_is_read_in_the_upload_format() {
    let plugins = tempfile::tempdir().unwrap();
    install_converter(plugins.path(), "");
    let app = app_with_plugins_from(plugins.path()).await;

    let (status, summary) = upload_pdf(&app, SCANNED_PDF).await;

    assert_ne!(status, StatusCode::CREATED, "{summary}");
    let books: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM book_files")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(books.0, 0);
}
