use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateUserUseCase, DownloadBookUseCase,
    GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetPluginConfigUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SearchBooksUseCase, SendBookToDeviceUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, FileStorage, UserRepository};
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::delivery::LocalDeviceDeliveryService;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqlitePluginConfigRepository, SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use serde_json::Value;
use std::fs::File;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

fn create_sample_epub(path: &std::path::Path) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.finish().unwrap();
}

async fn setup_app() -> (axum::Router, tempfile::TempDir, BookFile) {
    let dir = tempdir().unwrap();
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();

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

    let delivery_service = Arc::new(LocalDeviceDeliveryService::new(
        dir.path().join("outgoing"),
    ));
    let send_book_to_device_use_case = Arc::new(SendBookToDeviceUseCase::new(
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
        book_repo: book_repo.clone(),
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let author = author_repo.get_or_create("Victor Hugo").await.unwrap();
    let book = Book::new("Les Miserables", author.id, None, None).unwrap();
    book_repo.insert(&book).await.unwrap();

    let epub_disk_path = dir.path().join("books").join("miserables.epub");
    std::fs::create_dir_all(epub_disk_path.parent().unwrap()).unwrap();
    create_sample_epub(&epub_disk_path);

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "books/miserables.epub".to_string(),
        100,
    )
    .unwrap();
    file_repo.insert(&book_file).await.unwrap();

    (app_router(state), dir, book_file)
}

#[tokio::test]
async fn test_send_book_to_device_success_flow() {
    let (app, dir, book_file) = setup_app().await;

    let payload = serde_json::json!({
        "recipient_email": "mon_kindle@kindle.com"
    });

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/send-to-device", book_file.id))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let res_json: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(res_json["recipient_email"], "mon_kindle@kindle.com");
    assert_eq!(res_json["book_title"], "Les Miserables");
    assert_eq!(res_json["format"], "Epub");
    assert!(res_json["bytes_sent"].as_u64().unwrap() > 0);

    let outgoing_dir = dir.path().join("outgoing");
    assert!(outgoing_dir.exists());
    let entries: Vec<_> = std::fs::read_dir(outgoing_dir).unwrap().collect();
    assert!(!entries.is_empty());
}

#[tokio::test]
async fn test_send_book_to_device_invalid_email() {
    let (app, _, book_file) = setup_app().await;

    let payload = serde_json::json!({
        "recipient_email": "notanemail"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/send-to-device", book_file.id))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_send_book_to_device_not_found() {
    let (app, _, _) = setup_app().await;

    let payload = serde_json::json!({
        "recipient_email": "mon_kindle@kindle.com"
    });

    let fake_id = uuid::Uuid::new_v4();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{fake_id}/send-to-device"))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
