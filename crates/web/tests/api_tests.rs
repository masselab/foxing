use application::{
    DownloadBookUseCase, GetBookCoverUseCase, SearchBooksUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, FileStorage, UserRepository};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

#[tokio::test]
async fn test_api_books_list_and_download_flow() {
    let dir = tempdir().expect("Create temp dir");
    let pool = init_sqlite_pool("sqlite::memory:").await.expect("Init sqlite");

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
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
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(
        book_repo.clone(),
        file_storage.clone(),
    ));

    let plugin_config_repo = Arc::new(infrastructure::sqlite::SqlitePluginConfigRepository::new(pool.clone()));
    let plugin_registry = Arc::new(application::plugins::PluginRegistry::new());
    let list_plugins_use_case = Arc::new(application::use_cases::ListPluginsUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let get_plugin_config_use_case = Arc::new(application::use_cases::GetPluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let save_plugin_config_use_case = Arc::new(application::use_cases::SavePluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));

    let reader = Arc::new(infrastructure::reader::EpubContentReader::new());
    let compressor = Arc::new(infrastructure::compressor::EpubCompressor::new());
    let read_book_chapter_use_case = Arc::new(application::use_cases::ReadBookChapterUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader.clone(),
    ));
    let get_book_resource_use_case = Arc::new(application::use_cases::GetBookResourceUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader,
    ));
    let compress_book_use_case = Arc::new(application::use_cases::CompressBookUseCase::new(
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
    let password_hasher = Arc::new(infrastructure::auth::Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(application::use_cases::AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(application::use_cases::CreateUserUseCase::new(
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
        get_book_resource_use_case,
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
        user_repo,
        file_storage: file_storage.clone(),
        book_repo: book_repo.clone(),
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let app = app_router(state);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body_bytes[..], b"[]");

    let author = author_repo.get_or_create("Isaac Asimov").await.unwrap();
    let book = Book::new("Fondation", author.id, Some("Cycle de SF".into()), None).unwrap();
    book_repo.insert(&book).await.unwrap();

    let book_content = b"Binary stream for Fondation EPUB";
    let file_rel_path = "library/Isaac_Asimov/Fondation/Fondation.epub";
    file_storage.save_bytes(file_rel_path, book_content).await.unwrap();

    let book_file = BookFile::new(book.id, BookFormat::Epub, file_rel_path, book_content.len() as u64).unwrap();
    file_repo.insert(&book_file).await.unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(json_str.contains("Fondation"));
    assert!(json_str.contains("Isaac Asimov"));

    let download_uri = format!("/api/books/{}/download", book_file.id);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&download_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/epub+zip"
    );

    let mut stream = response.into_body().into_data_stream();
    let mut downloaded_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.unwrap();
        downloaded_bytes.extend_from_slice(&chunk);
    }
    assert_eq!(downloaded_bytes, book_content);
}

#[tokio::test]
async fn test_api_books_filtering_and_sorting() {
    let dir = tempdir().expect("Create temp dir");
    let pool = init_sqlite_pool("sqlite::memory:").await.expect("Init sqlite");

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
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
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(
        book_repo.clone(),
        file_storage.clone(),
    ));

    let plugin_config_repo = Arc::new(infrastructure::sqlite::SqlitePluginConfigRepository::new(pool.clone()));
    let plugin_registry = Arc::new(application::plugins::PluginRegistry::new());
    let list_plugins_use_case = Arc::new(application::use_cases::ListPluginsUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let get_plugin_config_use_case = Arc::new(application::use_cases::GetPluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let save_plugin_config_use_case = Arc::new(application::use_cases::SavePluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));

    let reader = Arc::new(infrastructure::reader::EpubContentReader::new());
    let compressor = Arc::new(infrastructure::compressor::EpubCompressor::new());
    let read_book_chapter_use_case = Arc::new(application::use_cases::ReadBookChapterUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader.clone(),
    ));
    let get_book_resource_use_case = Arc::new(application::use_cases::GetBookResourceUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader,
    ));
    let compress_book_use_case = Arc::new(application::use_cases::CompressBookUseCase::new(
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
    let password_hasher = Arc::new(infrastructure::auth::Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(application::use_cases::AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(application::use_cases::CreateUserUseCase::new(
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
        get_book_resource_use_case,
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
        user_repo,
        file_storage: file_storage.clone(),
        book_repo: book_repo.clone(),
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let app = app_router(state);

    let author_a = author_repo.get_or_create("Camus").await.unwrap();
    let author_b = author_repo.get_or_create("Zola").await.unwrap();

    let book1 = Book::new("La Peste", author_a.id, None, None).unwrap();
    let book2 = Book::new("Germinal", author_b.id, None, None).unwrap();
    book_repo.insert(&book1).await.unwrap();
    book_repo.insert(&book2).await.unwrap();

    let file1 = BookFile::new(book1.id, BookFormat::Epub, "path1.epub", 500).unwrap();
    let file2 = BookFile::new(book2.id, BookFormat::Pdf, "path2.pdf", 600).unwrap();
    file_repo.insert(&file1).await.unwrap();
    file_repo.insert(&file2).await.unwrap();

    let res_epub = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books?format=epub")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_epub.status(), StatusCode::OK);
    let bytes = res_epub.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(json_str.contains("La Peste"));
    assert!(!json_str.contains("Germinal"));

    let res_sort = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books?sort=title_asc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_sort.status(), StatusCode::OK);
    let bytes = res_sort.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(bytes.to_vec()).unwrap();
    let germinal_pos = json_str.find("Germinal").unwrap();
    let peste_pos = json_str.find("La Peste").unwrap();
    assert!(germinal_pos < peste_pos);
}
