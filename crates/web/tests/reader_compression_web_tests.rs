use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateUserUseCase, DownloadBookUseCase,
    GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetPluginConfigUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SearchBooksUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{
    AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, FileStorage,
    UserRepository,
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
use std::fs::File;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn build_test_epub(file_path: &std::path::Path) {
    let file = File::create(file_path).unwrap();
    let mut zip = ZipWriter::new(file);

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\"?>\n\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
            <rootfiles>\n\
                <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n\
            </rootfiles>\n\
        </container>",
    )
    .unwrap();

    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <package xmlns=\"http://www.idpf.org/2007/opf\" unique-identifier=\"BookId\" version=\"2.0\">\n\
            <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
                <dc:title>Roman d'Aventure</dc:title>\n\
                <dc:creator>Jules Verne</dc:creator>\n\
                <dc:language>fr</dc:language>\n\
            </metadata>\n\
            <manifest>\n\
                <item id=\"c1\" href=\"c1.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
            </manifest>\n\
            <spine>\n\
                <itemref idref=\"c1\"/>\n\
            </spine>\n\
        </package>",
    )
    .unwrap();

    zip.start_file("OEBPS/c1.xhtml", stored).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <html xmlns=\"http://www.w3.org/1999/xhtml\">\n\
        <head><title>Chapitre Premier</title></head>\n\
        <body><h1>Le Depart</h1><p>En l'annee 1872, la maison portant le numero 7 de Saville-row...</p></body>\n\
        </html>",
    )
    .unwrap();

    zip.finish().unwrap();
}

async fn setup_app() -> (axum::Router, tempfile::TempDir, BookFile, uuid::Uuid) {
    let dir = tempdir().unwrap();
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();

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

    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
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
        book_repo: book_repo.clone(),
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let author = author_repo.get_or_create("Jules Verne").await.unwrap();
    let book = Book::new("Roman d'Aventure", author.id, None, None).unwrap();
    book_repo.insert(&book).await.unwrap();

    let storage_rel_path = "books/verne.epub";
    let full_path = dir.path().join(storage_rel_path);
    std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
    build_test_epub(&full_path);
    let size = std::fs::metadata(&full_path).unwrap().len();

    let book_file = BookFile::new(book.id, BookFormat::Epub, storage_rel_path, size).unwrap();
    file_repo.insert(&book_file).await.unwrap();

    (app_router(state), dir, book_file, book.id)
}

#[tokio::test]
async fn test_reader_page_and_stream_and_chapter() {
    let (app, _dir, book_file, _book_id) = setup_app().await;

    let reader_req = Request::builder()
        .uri(format!("/reader/{}", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(reader_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(html.contains("Calibre Reader"));
    assert!(html.contains("reader-header"));
    assert!(html.contains("Aventure"));
    assert!(html.contains("Jules Verne"));
    assert!(html.contains("reader-bottom-bar"));
    assert!(html.contains("prev-bottom-btn"));
    assert!(html.contains("next-bottom-btn"));
    assert!(html.contains("touchstart"));
    assert!(html.contains("touchend"));

    let stream_req = Request::builder()
        .uri(format!("/api/books/{}/stream", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(stream_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers().get("content-type").unwrap(), "application/epub+zip");
    assert!(res.headers().get("content-disposition").unwrap().to_str().unwrap().contains("inline"));

    let chapter_req = Request::builder()
        .uri(format!("/api/books/{}/chapter/0", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(chapter_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["total_pages"], 1);
    assert!(json["html_content"].as_str().unwrap().contains("Saville-row"));

    let non_existent_req = Request::builder()
        .uri(format!("/api/books/{}/chapter/0", uuid::Uuid::new_v4()))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(non_existent_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_book_compression_endpoint() {
    let (app, _dir, book_file, _book_id) = setup_app().await;

    let compress_req = Request::builder()
        .uri(format!("/api/books/{}/compress", book_file.id))
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(compress_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    assert!(json["original_size_bytes"].as_u64().unwrap() > 0);
    assert!(json["compressed_size_bytes"].as_u64().unwrap() > 0);
    assert!(json["original_size_bytes"].as_u64().unwrap() >= json["compressed_size_bytes"].as_u64().unwrap());

    let bad_compress_req = Request::builder()
        .uri(format!("/api/books/{}/compress", uuid::Uuid::new_v4()))
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(bad_compress_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_update_book_metadata_endpoint() {
    let (app, _dir, _book_file, book_id) = setup_app().await;

    let patch_payload = serde_json::json!({
        "title": "Voyage au Centre de la Terre",
        "author_name": "Jules Gabriel Verne",
        "description": "Exploration des profondeurs souterraines"
    });

    let patch_req = Request::builder()
        .uri(format!("/api/books/{}", book_id))
        .method("PATCH")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&patch_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(patch_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["title"], "Voyage au Centre de la Terre");
    assert_eq!(json["description"], "Exploration des profondeurs souterraines");

    let bad_patch_req = Request::builder()
        .uri(format!("/api/books/{}", uuid::Uuid::new_v4()))
        .method("PATCH")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&patch_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(bad_patch_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
