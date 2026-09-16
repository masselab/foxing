use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateDeviceUseCase, CreateUserUseCase,
    DeleteDeviceUseCase, DownloadBookUseCase, GenerateOpdsFeedUseCase, GetBookCoverUseCase,
    GetPluginConfigUseCase, GetSmtpConfigUseCase, ListDevicesUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SaveSmtpConfigUseCase, SearchBooksUseCase,
    SendBookToDeviceUseCase, TestSmtpConnectionUseCase, UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::{
    AuthorRepository, BookFileRepository, BookRepository, DeviceRepository, FileStorage,
    SmtpConfigRepository, UserRepository,
};
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::delivery::LocalDeviceDeliveryService;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteDeviceRepository, SqlitePluginConfigRepository, SqliteSmtpConfigRepository,
    SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use serde_json::Value;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

async fn setup_test_app() -> axum::Router {
    let dir = tempdir().unwrap();
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let device_repo = Arc::new(SqliteDeviceRepository::new(pool.clone())) as Arc<dyn DeviceRepository>;
    let file_storage = Arc::new(LocalFileStorage::new(dir.path())) as Arc<dyn FileStorage>;

    let mut registry = MetadataExtractorRegistry::new();
    registry.register(Arc::new(EpubExtractor::new()));
    let extractor_service = Arc::new(registry);

    let upload_use_case = Arc::new(UploadBookUseCase::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        extractor_service,
    ));
    let download_use_case = Arc::new(DownloadBookUseCase::new(file_repo.clone(), file_storage.clone()));
    let search_books_use_case = Arc::new(SearchBooksUseCase::new(book_repo.clone()));
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(book_repo.clone(), file_storage.clone()));

    let plugin_config_repo = Arc::new(SqlitePluginConfigRepository::new(pool.clone()));
    let plugin_registry = Arc::new(application::plugins::PluginRegistry::new());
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

    let reader = Arc::new(EpubContentReader::new());
    let compressor = Arc::new(EpubCompressor::new());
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
    let update_book_metadata_use_case = Arc::new(UpdateBookMetadataUseCase::new(
        author_repo.clone(),
        book_repo.clone(),
    ));
    let generate_opds_feed_use_case = Arc::new(GenerateOpdsFeedUseCase::new(book_repo.clone()));

    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher,
    ));

    let delivery_service = Arc::new(LocalDeviceDeliveryService::new(
        dir.path().join("outgoing"),
    ));
    let send_book_to_device_use_case = Arc::new(SendBookToDeviceUseCase::new(
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        delivery_service.clone(),
    ));

    let list_devices_use_case = Arc::new(ListDevicesUseCase::new(device_repo.clone()));
    let create_device_use_case = Arc::new(CreateDeviceUseCase::new(device_repo.clone()));
    let delete_device_use_case = Arc::new(DeleteDeviceUseCase::new(device_repo.clone()));

    let smtp_config_repo = Arc::new(SqliteSmtpConfigRepository::new(pool.clone())) as Arc<dyn SmtpConfigRepository>;
    let get_smtp_config_use_case = Arc::new(GetSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let save_smtp_config_use_case = Arc::new(SaveSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let test_smtp_connection_use_case = Arc::new(TestSmtpConnectionUseCase::new(
        smtp_config_repo.clone(),
        delivery_service.clone(),
    ));

    let plugin_installer = Arc::new(infrastructure::plugins::FsPluginInstaller::new(dir.path().join("plugins")));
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

    app_router(state)
}

#[tokio::test]
async fn test_devices_api_and_settings_page_lifecycle() {
    let app = setup_test_app().await;

    let res_empty_page = app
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
        res_empty_page.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(empty_html.contains("Gestion des Liseuses"));
    assert!(empty_html.contains("Aucune liseuse enregistrée"));

    let create_payload = serde_json::json!({
        "name": "Kindle Paperwhite de Vincent",
        "email": "vincent@kindle.com",
        "kind": "kindle"
    });
    let res_create_json = app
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
    let create_resp_bytes = res_create_json.into_body().collect().await.unwrap().to_bytes();
    let created_dev: Value = serde_json::from_slice(&create_resp_bytes).unwrap();
    let device_id = created_dev["id"].as_str().unwrap().to_string();
    assert_eq!(created_dev["name"], "Kindle Paperwhite de Vincent");
    assert_eq!(created_dev["email"], "vincent@kindle.com");
    assert_eq!(created_dev["kind"], "Kindle");

    let res_list = app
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
        res_create_form.headers().get(header::LOCATION).unwrap().to_str().unwrap(),
        "/settings/devices"
    );

    let res_page_with_devices = app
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
        res_page_with_devices.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(page_html.contains("Kindle Paperwhite de Vincent"));
    assert!(page_html.contains("vincent@kindle.com"));
    assert!(page_html.contains("Kobo Clara HD"));
    assert!(page_html.contains("marie@kobo.com"));

    let res_delete_json = app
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
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/devices")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let list_after_bytes = res_list_after.into_body().collect().await.unwrap().to_bytes();
    let devices_after: Value = serde_json::from_slice(&list_after_bytes).unwrap();
    assert_eq!(devices_after.as_array().unwrap().len(), 1);
    let remaining_id = devices_after[0]["id"].as_str().unwrap();

    let res_delete_form = app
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
        res_delete_form.headers().get(header::LOCATION).unwrap().to_str().unwrap(),
        "/settings/devices"
    );
}
