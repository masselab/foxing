use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateUserUseCase, DownloadBookUseCase,
    GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetPluginConfigUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SearchBooksUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{
    AuthorRepository, BookFileRepository, BookRepository, FileStorage, UserRepository,
};
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqlitePluginConfigRepository, SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use serde_json::Value;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

async fn setup_app() -> axum::Router {
    let dir = tempdir().expect("tempdir");
    let pool = init_sqlite_pool("sqlite::memory:").await.expect("sqlite pool");

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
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
    let generate_opds_feed_use_case = Arc::new(GenerateOpdsFeedUseCase::new(
        book_repo.clone(),
    ));

    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher,
    ));

    let delivery_service = Arc::new(infrastructure::delivery::LocalDeviceDeliveryService::new(
        dir.path().join("outgoing"),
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
