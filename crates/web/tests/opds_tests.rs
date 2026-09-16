use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateUserUseCase, DownloadBookUseCase,
    GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetPluginConfigUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SearchBooksUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::prelude::*;
use domain::{
    AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, FileStorage,
    User, UserRepository, UserRole,
};
use http_body_util::BodyExt;
use infrastructure::auth::{hash_password, Sha256PasswordHasher};
use infrastructure::compressor::EpubCompressor;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::reader::EpubContentReader;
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

async fn create_test_app() -> (
    axum::Router,
    Arc<dyn BookRepository>,
    Arc<dyn AuthorRepository>,
    Arc<dyn BookFileRepository>,
    Arc<dyn UserRepository>,
) {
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
        user_repo: user_repo.clone(),
        file_storage,
        book_repo: book_repo.clone(),
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let router = app_router(state);
    (router, book_repo, author_repo, file_repo, user_repo)
}

#[tokio::test]
async fn test_opds_root_feed() {
    let (app, _, _, _, _) = create_test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/opds")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let content_type = response
        .headers()
        .get("content-type")
        .expect("content-type")
        .to_str()
        .expect("to_str");
    assert!(content_type.contains("application/atom+xml"));

    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8(body_bytes.to_vec()).unwrap();

    assert!(body_str.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));
    assert!(body_str.contains("<title>Bibliothèque Calibre</title>"));
    assert!(body_str.contains("/opds/books"));
    assert!(body_str.contains("/opds/recent"));
    assert!(body_str.contains("/opds/search"));
}

#[tokio::test]
async fn test_opds_books_and_recent_and_search_feeds() {
    let (app, book_repo, author_repo, file_repo, _) = create_test_app().await;

    let author = author_repo.get_or_create("Steve Klabnik").await.unwrap();

    let book = Book::new(
        "The Rust Programming Language".to_string(),
        author.id,
        None,
        Some("covers/rust.jpg".to_string()),
    )
    .unwrap();
    book_repo.insert(&book).await.unwrap();

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "books/rust.epub".to_string(),
        1024,
    )
    .unwrap();
    file_repo.insert(&book_file).await.unwrap();

    let res_books = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_books.status(), StatusCode::OK);
    let books_xml = String::from_utf8(res_books.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(books_xml.contains("<title>The Rust Programming Language</title>"));
    assert!(books_xml.contains("<name>Steve Klabnik</name>"));
    assert!(books_xml.contains(&format!("/api/books/{}/download", book_file.id)));
    assert!(books_xml.contains(&format!("/api/covers/{}", book.id)));

    let res_recent = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/recent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_recent.status(), StatusCode::OK);
    let recent_xml = String::from_utf8(res_recent.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(recent_xml.contains("<title>The Rust Programming Language</title>"));

    let res_search_hit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/search?q=Rust")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_search_hit.status(), StatusCode::OK);
    let search_hit_xml = String::from_utf8(res_search_hit.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(search_hit_xml.contains("<title>The Rust Programming Language</title>"));

    let res_search_miss = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/search?q=NonExistent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_search_miss.status(), StatusCode::OK);
    let search_miss_xml = String::from_utf8(res_search_miss.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(!search_miss_xml.contains("<title>The Rust Programming Language</title>"));
}

#[tokio::test]
async fn test_opds_basic_auth_protection() {
    let (app, _, _, _, user_repo) = create_test_app().await;

    let user = User::new(
        "ereader_user",
        hash_password("readersecret123"),
        UserRole::Member,
    )
    .unwrap();
    user_repo.save(&user).await.unwrap();

    let unauth_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);
    let auth_header = unauth_resp.headers().get("www-authenticate").unwrap().to_str().unwrap();
    assert!(auth_header.contains("Basic realm=\"Calibre Library\""));

    let wrong_auth = BASE64_STANDARD.encode("ereader_user:wrongpassword");
    let wrong_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Authorization", format!("Basic {wrong_auth}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_resp.status(), StatusCode::UNAUTHORIZED);

    let valid_auth = BASE64_STANDARD.encode("ereader_user:readersecret123");
    let valid_resp = app
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Authorization", format!("Basic {valid_auth}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(valid_resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_opds_html_portal_and_content_negotiation() {
    let (app, book_repo, author_repo, _, _) = create_test_app().await;

    let author = author_repo.get_or_create("Test Author").await.unwrap();
    let book = Book::new(
        "Kindle Reader Guide".to_string(),
        author.id,
        None,
        None,
    )
    .unwrap();
    book_repo.insert(&book).await.unwrap();

    let html_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Accept", "text/html,application/xhtml+xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html_content_type = html_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(html_content_type.contains("text/html"));
    let html_body = String::from_utf8(
        html_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html_body.contains("Guide Amazon Kindle"));
    assert!(html_body.contains("Kindle Reader Guide"));

    let xml_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Accept", "application/atom+xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(xml_resp.status(), StatusCode::OK);
    let xml_content_type = xml_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(xml_content_type.contains("application/atom+xml"));
    let xml_body = String::from_utf8(
        xml_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(xml_body.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));

    let query_xml_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds?format=xml")
                .header("Accept", "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(query_xml_resp.status(), StatusCode::OK);
    let query_content_type = query_xml_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(query_content_type.contains("application/atom+xml"));

    let kindle_resp = app
        .oneshot(
            Request::builder()
                .uri("/kindle")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kindle_resp.status(), StatusCode::OK);
    let kindle_body = String::from_utf8(
        kindle_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(kindle_body.contains("Guide Amazon Kindle"));
    assert!(kindle_body.contains("Kindle Reader Guide"));
}

