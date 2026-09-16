use application::use_cases::*;
use application::PluginRegistry;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::*;
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::delivery::{LocalDeviceDeliveryService, SmtpDeviceDeliveryService};
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry, PdfExtractor};
use infrastructure::import::SqliteCalibreImporter;
use infrastructure::plugins::FsPluginInstaller;
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteDeviceRepository, SqlitePluginConfigRepository, SqliteSmtpConfigRepository,
    SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use serde_json::Value;
use sqlx::sqlite::SqlitePoolOptions;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

async fn setup_test_app() -> (axum::Router, tempfile::TempDir) {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let file_storage = Arc::new(LocalFileStorage::new(storage_dir.path()));

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let plugin_config_repo =
        Arc::new(SqlitePluginConfigRepository::new(pool.clone())) as Arc<dyn PluginConfigRepository>;

    let mut extractor_registry = MetadataExtractorRegistry::new();
    extractor_registry.register(Arc::new(EpubExtractor::new()));
    extractor_registry.register(Arc::new(PdfExtractor::new()));
    let extractor_service = Arc::new(extractor_registry);

    let plugin_registry = Arc::new(PluginRegistry::new());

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
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(book_repo.clone(), file_storage.clone()));
    let list_plugins_use_case = Arc::new(ListPluginsUseCase::new(plugin_registry.clone(), plugin_config_repo.clone()));
    let get_plugin_config_use_case = Arc::new(GetPluginConfigUseCase::new(plugin_registry.clone(), plugin_config_repo.clone()));
    let save_plugin_config_use_case = Arc::new(SavePluginConfigUseCase::new(plugin_registry.clone(), plugin_config_repo.clone()));

    let reader = Arc::new(EpubContentReader::new());
    let read_book_chapter_use_case = Arc::new(ReadBookChapterUseCase::new(file_repo.clone(), file_storage.clone(), reader.clone()));
    let get_book_resource_use_case = Arc::new(application::GetBookResourceUseCase::new(file_repo.clone(), file_storage.clone(), reader));

    let compressor = Arc::new(EpubCompressor::new());
    let compress_book_use_case = Arc::new(CompressBookUseCase::new(file_repo.clone(), file_storage.clone(), compressor));
    let update_book_metadata_use_case = Arc::new(UpdateBookMetadataUseCase::new(author_repo.clone(), book_repo.clone()));
    let generate_opds_feed_use_case = Arc::new(GenerateOpdsFeedUseCase::new(book_repo.clone()));

    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(user_repo.clone(), password_hasher.clone()));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(user_repo.clone(), password_hasher));

    let device_repo = Arc::new(SqliteDeviceRepository::new(pool.clone())) as Arc<dyn DeviceRepository>;
    let list_devices_use_case = Arc::new(ListDevicesUseCase::new(device_repo.clone()));
    let create_device_use_case = Arc::new(CreateDeviceUseCase::new(device_repo.clone()));
    let delete_device_use_case = Arc::new(DeleteDeviceUseCase::new(device_repo.clone()));

    let smtp_config_repo = Arc::new(SqliteSmtpConfigRepository::new(pool.clone())) as Arc<dyn SmtpConfigRepository>;
    let local_delivery = Arc::new(LocalDeviceDeliveryService::new(storage_dir.path().join("outgoing")));
    let smtp_delivery_service = Arc::new(SmtpDeviceDeliveryService::new(smtp_config_repo.clone(), Some(local_delivery)));

    let send_book_to_device_use_case = Arc::new(SendBookToDeviceUseCase::new(
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        smtp_delivery_service.clone(),
    ));

    let get_smtp_config_use_case = Arc::new(GetSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let save_smtp_config_use_case = Arc::new(SaveSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let test_smtp_connection_use_case = Arc::new(TestSmtpConnectionUseCase::new(smtp_config_repo.clone(), smtp_delivery_service));

    let plugin_installer = Arc::new(FsPluginInstaller::new(storage_dir.path().join("plugins")));
    let install_plugin_use_case = Arc::new(InstallPluginUseCase::new(plugin_registry.clone(), plugin_installer.clone()));
    let delete_plugin_use_case = Arc::new(DeletePluginUseCase::new(plugin_registry.clone(), plugin_config_repo.clone(), plugin_installer));

    let calibre_importer = Arc::new(SqliteCalibreImporter::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));
    let import_calibre_use_case = Arc::new(ImportCalibreUseCase::new(calibre_importer));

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

async fn create_mock_calibre_library(dir: &std::path::Path) -> std::path::PathBuf {
    let db_path = dir.join("metadata.db");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .unwrap();

    sqlx::query(
        r#"
        CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT NOT NULL, has_cover BOOL DEFAULT 0);
        CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
        CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL);
        CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text TEXT NOT NULL);
        CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT NOT NULL, uncompressed_size INTEGER NOT NULL, name TEXT NOT NULL);
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Jules Verne')").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (1, 'Vingt mille lieues sous les mers', 'Jules Verne/Vingt mille lieues (1)', 1)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (1, 1)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO comments (book, text) VALUES (1, '<p>Un voyage extraordinaire.</p>')").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1234, 'Vingt mille lieues')").execute(&pool).await.unwrap();

    let book_dir = dir.join("Jules Verne/Vingt mille lieues (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Vingt mille lieues.epub"), b"mock epub data").unwrap();
    std::fs::write(book_dir.join("cover.jpg"), b"mock cover data").unwrap();

    db_path
}

#[tokio::test]
async fn test_render_import_page_ssr() {
    let (app, _storage) = setup_test_app().await;

    let req_fr = Request::builder()
        .uri("/settings/import")
        .body(Body::empty())
        .unwrap();

    let res_fr = app.clone().oneshot(req_fr).await.unwrap();
    assert_eq!(res_fr.status(), StatusCode::OK);
    let html_fr = String::from_utf8(res_fr.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html_fr.contains("Importer une Bibliothèque Calibre"));
    assert!(html_fr.contains("/api/import/calibre/path"));
    assert!(html_fr.contains("/api/import/calibre/upload"));

    let req_en = Request::builder()
        .uri("/settings/import?lang=en")
        .body(Body::empty())
        .unwrap();

    let res_en = app.clone().oneshot(req_en).await.unwrap();
    assert_eq!(res_en.status(), StatusCode::OK);
    let html_en = String::from_utf8(res_en.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html_en.contains("Import a Calibre Library"));
    assert!(html_en.contains("Server Directory"));
}

#[tokio::test]
async fn test_import_from_path_json_and_html() {
    let (app, _storage) = setup_test_app().await;
    let calibre_tmp = tempdir().unwrap();
    create_mock_calibre_library(calibre_tmp.path()).await;

    let path_str = calibre_tmp.path().to_str().unwrap();
    let form_body = format!("path={}", path_str.replace(' ', "+"));

    let req_json = Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Body::from(form_body.clone()))
        .unwrap();

    let res_json = app.clone().oneshot(req_json).await.unwrap();
    assert_eq!(res_json.status(), StatusCode::OK);
    let bytes = res_json.into_body().collect().await.unwrap().to_bytes();
    let rep: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(rep["books_imported"], 1);
    assert_eq!(rep["authors_imported"], 1);
    assert_eq!(rep["files_imported"], 1);
    assert_eq!(rep["books_skipped"], 0);

    let req_html = Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "text/html")
        .body(Body::from(form_body))
        .unwrap();

    let res_html = app.clone().oneshot(req_html).await.unwrap();
    assert_eq!(res_html.status(), StatusCode::OK);
    let html = String::from_utf8(res_html.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(html.contains("Rapport d'importation"));
    assert!(html.contains("Livres ignorés (doublons)"));

    let empty_req = Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Body::from("path="))
        .unwrap();

    let empty_res = app.clone().oneshot(empty_req).await.unwrap();
    assert_eq!(empty_res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_import_from_upload_db_and_zip() {
    let (app, _storage) = setup_test_app().await;
    let calibre_tmp = tempdir().unwrap();
    let db_path = create_mock_calibre_library(calibre_tmp.path()).await;
    let db_bytes = std::fs::read(&db_path).unwrap();

    let boundary = "---------------------------boundary999";
    let mut db_multipart = Vec::new();
    db_multipart.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    db_multipart.extend_from_slice(b"Content-Disposition: form-data; name=\"file\"; filename=\"metadata.db\"\r\n");
    db_multipart.extend_from_slice(b"Content-Type: application/x-sqlite3\r\n\r\n");
    db_multipart.extend_from_slice(&db_bytes);
    db_multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let req_db = Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .header(header::ACCEPT, "application/json")
        .body(Body::from(db_multipart))
        .unwrap();

    let res_db = app.clone().oneshot(req_db).await.unwrap();
    assert_eq!(res_db.status(), StatusCode::CREATED);
    let db_rep: Value = serde_json::from_slice(&res_db.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(db_rep["books_imported"], 1);
    assert_eq!(db_rep["authors_imported"], 1);

    let mut zip_buffer = Vec::new();
    {
        let mut zip = ZipWriter::new(std::io::Cursor::new(&mut zip_buffer));
        let options = SimpleFileOptions::default();

        zip.start_file("metadata.db", options).unwrap();
        zip.write_all(&db_bytes).unwrap();

        zip.start_file("Jules Verne/Vingt mille lieues (1)/Vingt mille lieues.epub", options).unwrap();
        zip.write_all(b"mock epub in zip").unwrap();

        zip.finish().unwrap();
    }

    let boundary2 = "---------------------------boundary888";
    let mut zip_multipart = Vec::new();
    zip_multipart.extend_from_slice(format!("--{boundary2}\r\n").as_bytes());
    zip_multipart.extend_from_slice(b"Content-Disposition: form-data; name=\"file\"; filename=\"library.zip\"\r\n");
    zip_multipart.extend_from_slice(b"Content-Type: application/zip\r\n\r\n");
    zip_multipart.extend_from_slice(&zip_buffer);
    zip_multipart.extend_from_slice(format!("\r\n--{boundary2}--\r\n").as_bytes());

    let req_zip = Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary2}"))
        .header(header::ACCEPT, "application/json")
        .body(Body::from(zip_multipart))
        .unwrap();

    let res_zip = app.clone().oneshot(req_zip).await.unwrap();
    assert_eq!(res_zip.status(), StatusCode::CREATED);
    let zip_rep: Value = serde_json::from_slice(&res_zip.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(zip_rep["books_skipped"], 1);
}
