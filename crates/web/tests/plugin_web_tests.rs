use application::plugins::PluginRegistry;
use application::use_cases::{
    CompressBookUseCase, DownloadBookUseCase, GetBookCoverUseCase, GetPluginConfigUseCase,
    ListPluginsUseCase, ReadBookChapterUseCase, SavePluginConfigUseCase, SearchBooksUseCase,
    UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{
    AuthorRepository, BookFileRepository, BookRepository, FileStorage, PluginConfigRepository,
    UserRepository,
};
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::plugins::DeDrmPlugin;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqlitePluginConfigRepository, SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

async fn setup_test_app() -> (axum::Router, tempfile::TempDir) {
    let storage_dir = tempdir().unwrap();
    let db_path = storage_dir.path().join("test.db");
    let db_url = format!("sqlite://{}?mode=rwc", db_path.display());
    let pool = init_sqlite_pool(&db_url).await.unwrap();

    let file_storage = Arc::new(LocalFileStorage::new(storage_dir.path().to_str().unwrap())) as Arc<dyn FileStorage>;

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let plugin_config_repo = Arc::new(SqlitePluginConfigRepository::new(pool.clone())) as Arc<dyn PluginConfigRepository>;

    let plugin_registry = PluginRegistry::new();
    plugin_registry.register_preprocessor(Arc::new(DeDrmPlugin::new()));
    let plugin_registry = Arc::new(plugin_registry);

    let mut extractor_registry = MetadataExtractorRegistry::new();
    extractor_registry.register(Arc::new(EpubExtractor::new()));
    let extractor_service = Arc::new(extractor_registry);

    let upload_use_case = Arc::new(
        UploadBookUseCase::new(
            author_repo.clone(),
            book_repo.clone(),
            file_repo.clone(),
            file_storage.clone(),
            extractor_service,
        )
        .with_plugins(plugin_registry.clone(), plugin_config_repo.clone()),
    );
    let download_use_case = Arc::new(DownloadBookUseCase::new(file_repo.clone(), file_storage.clone()));
    let search_books_use_case = Arc::new(SearchBooksUseCase::new(book_repo.clone()));
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(
        book_repo.clone(),
        file_storage.clone(),
    ));
    let list_plugins_use_case = Arc::new(ListPluginsUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let get_plugin_config_use_case = Arc::new(GetPluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let save_plugin_config_use_case = Arc::new(SavePluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let reader = Arc::new(infrastructure::reader::EpubContentReader::new());
    let compressor = Arc::new(infrastructure::compressor::EpubCompressor::new());
    let read_book_chapter_use_case = Arc::new(ReadBookChapterUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader.clone(),
    ));
    let get_book_resource_use_case = Arc::new(application::GetBookResourceUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader,
    ));
    let compress_book_use_case = Arc::new(CompressBookUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        compressor,
    ));
    let update_book_metadata_use_case = Arc::new(application::use_cases::UpdateBookMetadataUseCase::new(
        author_repo.clone(),
        book_repo.clone(),
    ));
    let generate_opds_feed_use_case = Arc::new(application::use_cases::GenerateOpdsFeedUseCase::new(
        book_repo.clone(),
    ));

    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(application::use_cases::AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(application::use_cases::CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher,
    ));

    let delivery_service = Arc::new(infrastructure::delivery::LocalDeviceDeliveryService::new(
        storage_dir.path().join("outgoing"),
    ));
    let send_book_to_device_use_case = Arc::new(application::use_cases::SendBookToDeviceUseCase::new(
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        delivery_service.clone(),
    ));

    let device_repo = Arc::new(infrastructure::sqlite::SqliteDeviceRepository::new(pool.clone())) as Arc<dyn domain::DeviceRepository>;
    let list_devices_use_case = Arc::new(application::ListDevicesUseCase::new(device_repo.clone()));
    let create_device_use_case = Arc::new(application::CreateDeviceUseCase::new(device_repo.clone()));
    let delete_device_use_case = Arc::new(application::DeleteDeviceUseCase::new(device_repo.clone()));

    let smtp_config_repo = Arc::new(infrastructure::sqlite::SqliteSmtpConfigRepository::new(pool.clone())) as Arc<dyn domain::SmtpConfigRepository>;
    let get_smtp_config_use_case = Arc::new(application::GetSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let save_smtp_config_use_case = Arc::new(application::SaveSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let test_smtp_connection_use_case = Arc::new(application::TestSmtpConnectionUseCase::new(
        smtp_config_repo.clone(),
        delivery_service.clone(),
    ));

    let plugin_installer = Arc::new(infrastructure::plugins::FsPluginInstaller::new(storage_dir.path().join("plugins")));
    let install_plugin_use_case = Arc::new(application::use_cases::InstallPluginUseCase::new(
        plugin_registry.clone(),
        plugin_installer.clone(),
    ));
    let delete_plugin_use_case = Arc::new(application::use_cases::DeletePluginUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
        plugin_installer,
    ));

    let calibre_importer = Arc::new(infrastructure::import::SqliteCalibreImporter::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));
    let import_calibre_use_case = Arc::new(application::ImportCalibreUseCase::new(calibre_importer));

    let state = AppState {
        upload_use_case,
        download_use_case,
        search_books_use_case,
        get_book_cover_use_case,
        list_plugins_use_case,
        get_plugin_config_use_case,
        save_plugin_config_use_case,
        install_plugin_use_case,
        delete_plugin_use_case,
        read_book_chapter_use_case,
        compress_book_use_case,
        update_book_metadata_use_case,
        generate_opds_feed_use_case,
        authenticate_user_use_case,
        create_user_use_case,
        send_book_to_device_use_case,
        list_devices_use_case,
        create_device_use_case,
        delete_device_use_case,
        get_smtp_config_use_case,
        save_smtp_config_use_case,
        test_smtp_connection_use_case,
        import_calibre_use_case,
        get_book_resource_use_case,
        user_repo,
        file_storage,
        book_repo,
        file_repo,
        device_repo,
        smtp_config_repo,
    };

    (app_router(state), storage_dir)
}

#[tokio::test]
async fn test_plugin_config_api_lifecycle() {
    let (app, _dir) = setup_test_app().await;

    let list_req = Request::builder()
        .uri("/api/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let list_res = app.clone().oneshot(list_req).await.unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let list_bytes = list_res.into_body().collect().await.unwrap().to_bytes();
    let list_json: serde_json::Value = serde_json::from_slice(&list_bytes).unwrap();
    let plugins = list_json.as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["metadata"]["id"], "dedrm");

    let mut new_config = std::collections::HashMap::new();
    new_config.insert("kindle_serials".to_string(), serde_json::json!(["B001122334455667"]));
    new_config.insert("auto_decrypt".to_string(), serde_json::json!(true));

    let save_payload = serde_json::json!({
        "enabled": true,
        "config": new_config
    });

    let put_req = Request::builder()
        .uri("/api/plugins/dedrm/config")
        .method("PUT")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&save_payload).unwrap()))
        .unwrap();

    let put_res = app.clone().oneshot(put_req).await.unwrap();
    assert_eq!(put_res.status(), StatusCode::NO_CONTENT);

    let get_req = Request::builder()
        .uri("/api/plugins/dedrm/config")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let get_res = app.clone().oneshot(get_req).await.unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let get_bytes = get_res.into_body().collect().await.unwrap().to_bytes();
    let get_json: serde_json::Value = serde_json::from_slice(&get_bytes).unwrap();
    assert_eq!(get_json["enabled"], true);
    assert_eq!(get_json["config"]["values"]["kindle_serials"], serde_json::json!(["B001122334455667"]));
}

#[tokio::test]
async fn test_settings_page_ssr_rendering() {
    let (app, _dir) = setup_test_app().await;

    let req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(body.contains("Configuration des Plugins"));
    assert!(body.contains("DeDRM Plugin"));
    assert!(body.contains("Déchiffrement automatique"));
    assert!(body.contains("Numéros de série Kindle"));
    assert!(body.contains("Clé privée Adobe Adept"));
    assert!(body.contains("Installer un plugin"));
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
    let (app, _dir) = setup_test_app().await;

    let zip_bytes = create_test_zip();
    let boundary = "---------------------------boundary123";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"plugin_file\"; filename=\"my_formatter.zip\"\r\n");
    body.extend_from_slice(b"Content-Type: application/zip\r\n\r\n");
    body.extend_from_slice(&zip_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let upload_req = Request::builder()
        .uri("/api/plugins/upload")
        .method("POST")
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .header("Accept", "application/json")
        .body(Body::from(body))
        .unwrap();

    let upload_res = app.clone().oneshot(upload_req).await.unwrap();
    assert_eq!(upload_res.status(), StatusCode::CREATED);

    let page_req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let page_res = app.clone().oneshot(page_req).await.unwrap();
    assert_eq!(page_res.status(), StatusCode::OK);
    let page_body = String::from_utf8(page_res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(page_body.contains("Custom Formatter"));
    assert!(page_body.contains("/api/plugins/my_formatter/delete"));

    let delete_req = Request::builder()
        .uri("/api/plugins/my_formatter/delete")
        .method("POST")
        .header("Accept", "text/html")
        .body(Body::empty())
        .unwrap();

    let delete_res = app.clone().oneshot(delete_req).await.unwrap();
    assert_eq!(delete_res.status(), StatusCode::SEE_OTHER);

    let page_after_req = Request::builder()
        .uri("/settings/plugins")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let page_after_res = app.clone().oneshot(page_after_req).await.unwrap();
    let page_after_body = String::from_utf8(page_after_res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(!page_after_body.contains("Custom Formatter"));
}
