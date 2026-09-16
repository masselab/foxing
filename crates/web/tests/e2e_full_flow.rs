use application::{
    DownloadBookUseCase, GetBookCoverUseCase, SearchBooksUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use domain::{
    AuthorRepository, BookFileRepository, BookFormat, BookRepository, BookSummary, FileStorage,
};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
};
use infrastructure::storage::LocalFileStorage;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use std::io::{Cursor, Write};
use std::sync::Arc;
use tempfile::{tempdir, TempDir};
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

struct TestEpubFixture {
    bytes: Vec<u8>,
    sha256_digest: [u8; 32],
    cover_bytes: Vec<u8>,
    title: String,
    author: String,
    description: String,
}

fn create_valid_jpeg_cover() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0xFF, 0xC0, 0x00, 0x0B, 0x08,
        0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00, 0x1F, 0x00, 0x00, 0x01,
        0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0xFF, 0xDA, 0x00, 0x08,
        0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0xBF, 0x00, 0xFF, 0xD9,
    ]
}

fn generate_test_epub_fixture() -> TestEpubFixture {
    let title = "Vingt Mille Lieues sous les mers".to_string();
    let author = "Jules Verne".to_string();
    let description = "Un voyage extraordinaire dans les profondeurs oceaniques.".to_string();
    let cover_bytes = create_valid_jpeg_cover();

    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);

    let stored_options =
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated_options =
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored_options)
        .expect("Write mimetype file");
    zip.write_all(b"application/epub+zip")
        .expect("Write mimetype data");

    zip.start_file("META-INF/container.xml", deflated_options)
        .expect("Write container file");
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
    )
    .expect("Write container data");

    zip.start_file("OEBPS/cover.jpg", deflated_options)
        .expect("Write cover file");
    zip.write_all(&cover_bytes).expect("Write cover data");

    zip.start_file("OEBPS/chapter1.xhtml", deflated_options)
        .expect("Write chapter file");
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapitre 1</title></head>
<body><p>En avant vers le Nautilus!</p></body>
</html>"#,
    )
    .expect("Write chapter data");

    zip.start_file("OEBPS/content.opf", deflated_options)
        .expect("Write content opf");
    let content_opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="pub-id">urn:uuid:12345678-1234-5678-1234-567812345678</dc:identifier>
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:description>{description}</dc:description>
    <dc:language>fr</dc:language>
    <meta name="cover" content="cover-image"/>
  </metadata>
  <manifest>
    <item id="cover-image" href="cover.jpg" media-type="image/jpeg" properties="cover-image"/>
    <item id="chapter1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="chapter1"/>
  </spine>
</package>"#
    );
    zip.write_all(content_opf.as_bytes())
        .expect("Write content opf data");

    zip.finish().expect("Finish zip");
    let bytes = buffer.into_inner();

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest_output = hasher.finalize();
    let mut sha256_digest = [0u8; 32];
    sha256_digest.copy_from_slice(&digest_output);

    TestEpubFixture {
        bytes,
        sha256_digest,
        cover_bytes,
        title,
        author,
        description,
    }
}

async fn setup_test_application() -> (Router, TempDir, SqlitePool) {
    let temp_directory = tempdir().expect("Create temporary directory");
    let pool = init_sqlite_pool("sqlite::memory:")
        .await
        .expect("Initialize sqlite memory pool");

    let author_repo =
        Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo =
        Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo =
        Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let file_storage =
        Arc::new(LocalFileStorage::new(temp_directory.path())) as Arc<dyn FileStorage>;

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
    let download_use_case =
        Arc::new(DownloadBookUseCase::new(file_repo.clone(), file_storage.clone()));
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

    let user_repo = Arc::new(infrastructure::sqlite::SqliteUserRepository::new(pool.clone()))
        as Arc<dyn domain::UserRepository>;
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
        temp_directory.path().join("outgoing"),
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

    let plugin_installer = Arc::new(infrastructure::plugins::FsPluginInstaller::new(temp_directory.path().join("plugins")));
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

    let app_state = AppState {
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
        file_storage,
        book_repo,
        file_repo,
        device_repo,
        smtp_config_repo,
    };

    let router = app_router(app_state);
    (router, temp_directory, pool)
}

fn build_multipart_upload_request(filename: &str, file_bytes: &[u8]) -> Request<Body> {
    let boundary = "----WebKitFormBoundaryE2ETestSuiteFullFlow";
    let mut body_bytes = Vec::new();
    body_bytes.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body_bytes.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n")
            .as_bytes(),
    );
    body_bytes.extend_from_slice(b"Content-Type: application/epub+zip\r\n\r\n");
    body_bytes.extend_from_slice(file_bytes);
    body_bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    Request::builder()
        .method("POST")
        .uri("/api/books/upload")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body_bytes))
        .expect("Build multipart upload request")
}

#[tokio::test]
async fn test_ebook_full_lifecycle_e2e() {
    let fixture = generate_test_epub_fixture();
    let (app, temp_dir, pool) = setup_test_application().await;

    let upload_request =
        build_multipart_upload_request("vingt_mille_lieues.epub", &fixture.bytes);
    let upload_response = app
        .clone()
        .oneshot(upload_request)
        .await
        .expect("Execute upload request");

    assert_eq!(upload_response.status(), StatusCode::CREATED);
    let response_body_bytes = upload_response
        .into_body()
        .collect()
        .await
        .expect("Collect upload response body")
        .to_bytes();
    let summary: BookSummary = serde_json::from_slice(&response_body_bytes)
        .expect("Deserialize BookSummary from response");

    assert_eq!(summary.title, fixture.title);
    assert_eq!(summary.author_name, fixture.author);
    assert_eq!(summary.description.as_deref(), Some(fixture.description.as_str()));
    assert_eq!(summary.formats, vec![BookFormat::Epub]);
    assert_eq!(summary.file_ids.len(), 1);
    assert!(summary.cover_path.is_some());

    let file_id = summary.file_ids[0];
    let book_id = summary.id;

    let base_storage_path = temp_dir.path();
    let author_storage_directory = base_storage_path.join("library").join(&fixture.author);
    let book_storage_directory = author_storage_directory.join(&fixture.title);
    let persisted_book_file =
        book_storage_directory.join(format!("{}.epub", &fixture.title));
    let persisted_cover_file = book_storage_directory.join("cover.jpg");

    assert!(persisted_book_file.exists());
    let persisted_file_bytes =
        std::fs::read(&persisted_book_file).expect("Read persisted book file");
    assert_eq!(persisted_file_bytes, fixture.bytes);

    assert!(persisted_cover_file.exists());
    let persisted_cover_bytes =
        std::fs::read(&persisted_cover_file).expect("Read persisted cover file");
    assert_eq!(persisted_cover_bytes, fixture.cover_bytes);

    let temporary_directory = base_storage_path.join("tmp");
    if temporary_directory.exists() {
        let remaining_temp_entries = std::fs::read_dir(&temporary_directory)
            .expect("Read tmp directory")
            .collect::<Vec<_>>();
        assert!(remaining_temp_entries.is_empty());
    }

    let author_row = sqlx::query("SELECT id, name FROM authors WHERE name = ?")
        .bind(&fixture.author)
        .fetch_one(&pool)
        .await
        .expect("Query author from database");
    let author_db_id: String = author_row.get("id");
    let author_db_name: String = author_row.get("name");
    assert_eq!(author_db_name, fixture.author);

    let book_row =
        sqlx::query("SELECT id, title, author_id, description, cover_path FROM books WHERE id = ?")
            .bind(book_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("Query book from database");
    let book_db_title: String = book_row.get("title");
    let book_db_author_id: String = book_row.get("author_id");
    let book_db_description: Option<String> = book_row.get("description");
    let book_db_cover_path: Option<String> = book_row.get("cover_path");

    assert_eq!(book_db_title, fixture.title);
    assert_eq!(book_db_author_id, author_db_id);
    assert_eq!(book_db_description, Some(fixture.description.clone()));
    assert_eq!(book_db_cover_path, summary.cover_path);

    let file_row =
        sqlx::query("SELECT id, book_id, format, file_path, size_bytes FROM book_files WHERE id = ?")
            .bind(file_id.to_string())
            .fetch_one(&pool)
            .await
            .expect("Query book file from database");
    let file_db_book_id: String = file_row.get("book_id");
    let file_db_format: String = file_row.get("format");
    let file_db_size: i64 = file_row.get("size_bytes");

    assert_eq!(file_db_book_id, book_id.to_string());
    assert_eq!(file_db_format, "epub");
    assert_eq!(file_db_size, fixture.bytes.len() as i64);

    let ssr_catalog_request = Request::builder()
        .method("GET")
        .uri("/")
        .body(Body::empty())
        .expect("Build SSR catalog request");
    let ssr_catalog_response = app
        .clone()
        .oneshot(ssr_catalog_request)
        .await
        .expect("Execute SSR catalog request");

    assert_eq!(ssr_catalog_response.status(), StatusCode::OK);
    let catalog_html_bytes = ssr_catalog_response
        .into_body()
        .collect()
        .await
        .expect("Collect SSR catalog HTML body")
        .to_bytes();
    let catalog_html =
        String::from_utf8(catalog_html_bytes.to_vec()).expect("Parse HTML response as UTF-8");

    assert!(catalog_html.contains(&fixture.title));
    assert!(catalog_html.contains(&fixture.author));
    assert!(catalog_html.contains(&format!("/api/covers/{book_id}")));
    assert!(catalog_html.contains(&format!("/api/books/{file_id}/download")));

    let download_uri = format!("/api/books/{file_id}/download");
    let download_request = Request::builder()
        .method("GET")
        .uri(&download_uri)
        .body(Body::empty())
        .expect("Build download request");
    let download_response = app
        .clone()
        .oneshot(download_request)
        .await
        .expect("Execute download request");

    assert_eq!(download_response.status(), StatusCode::OK);
    assert_eq!(
        download_response
            .headers()
            .get("content-type")
            .expect("Download response missing content-type header"),
        "application/epub+zip"
    );
    assert_eq!(
        download_response
            .headers()
            .get("content-length")
            .expect("Download response missing content-length header"),
        fixture.bytes.len().to_string().as_str()
    );

    let mut download_stream = download_response.into_body().into_data_stream();
    let mut downloaded_bytes = Vec::new();
    let mut stream_hasher = Sha256::new();

    while let Some(chunk_result) = download_stream.next().await {
        let chunk = chunk_result.expect("Receive stream chunk");
        stream_hasher.update(&chunk);
        downloaded_bytes.extend_from_slice(&chunk);
    }

    let calculated_digest = stream_hasher.finalize();
    assert_eq!(calculated_digest.as_slice(), &fixture.sha256_digest);
    assert_eq!(downloaded_bytes, fixture.bytes);

    let cover_uri = format!("/api/covers/{book_id}");
    let cover_request = Request::builder()
        .method("GET")
        .uri(&cover_uri)
        .body(Body::empty())
        .expect("Build cover request");
    let cover_response = app
        .clone()
        .oneshot(cover_request)
        .await
        .expect("Execute cover request");

    assert_eq!(cover_response.status(), StatusCode::OK);
    assert_eq!(
        cover_response
            .headers()
            .get("content-type")
            .expect("Cover response missing content-type header"),
        "image/jpeg"
    );

    let mut cover_stream = cover_response.into_body().into_data_stream();
    let mut downloaded_cover_bytes = Vec::new();

    while let Some(chunk_result) = cover_stream.next().await {
        let chunk = chunk_result.expect("Receive cover stream chunk");
        downloaded_cover_bytes.extend_from_slice(&chunk);
    }

    assert_eq!(downloaded_cover_bytes, fixture.cover_bytes);
}

fn generate_large_test_epub_fixture() -> TestEpubFixture {
    let title = "Le Comte de Monte-Cristo".to_string();
    let author = "Alexandre Dumas".to_string();
    let description = "Un grand roman volumineux depassant les limites par defaut.".to_string();
    let cover_bytes = create_valid_jpeg_cover();

    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);

    let stored_options =
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated_options =
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored_options)
        .expect("Write mimetype file");
    zip.write_all(b"application/epub+zip")
        .expect("Write mimetype data");

    zip.start_file("META-INF/container.xml", deflated_options)
        .expect("Write container file");
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
    )
    .expect("Write container data");

    zip.start_file("OEBPS/cover.jpg", deflated_options)
        .expect("Write cover file");
    zip.write_all(&cover_bytes).expect("Write cover data");

    zip.start_file("OEBPS/chapter1.xhtml", deflated_options)
        .expect("Write chapter file");
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapitre 1</title></head>
<body><p>Edmond Dantes arrive a Marseille.</p></body>
</html>"#,
    )
    .expect("Write chapter data");

    zip.start_file("OEBPS/large_payload.dat", stored_options)
        .expect("Write large payload file");
    let large_chunk = vec![b'X'; 3 * 1024 * 1024];
    zip.write_all(&large_chunk).expect("Write large payload data");

    zip.start_file("OEBPS/content.opf", deflated_options)
        .expect("Write content opf");
    let content_opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="pub-id">urn:uuid:87654321-4321-4321-4321-876543210987</dc:identifier>
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:description>{description}</dc:description>
    <dc:language>fr</dc:language>
    <meta name="cover" content="cover-image"/>
  </metadata>
  <manifest>
    <item id="cover-image" href="cover.jpg" media-type="image/jpeg" properties="cover-image"/>
    <item id="chapter1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="large-data" href="large_payload.dat" media-type="application/octet-stream"/>
  </manifest>
  <spine>
    <itemref idref="chapter1"/>
  </spine>
</package>"#
    );
    zip.write_all(content_opf.as_bytes())
        .expect("Write content opf data");

    zip.finish().expect("Finish zip");
    let bytes = buffer.into_inner();

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest_output = hasher.finalize();
    let mut sha256_digest = [0u8; 32];
    sha256_digest.copy_from_slice(&digest_output);

    TestEpubFixture {
        bytes,
        sha256_digest,
        cover_bytes,
        title,
        author,
        description,
    }
}

#[tokio::test]
async fn test_upload_book_exceeding_default_2mb_limit() {
    let fixture = generate_large_test_epub_fixture();
    assert!(fixture.bytes.len() > 3 * 1024 * 1024);

    let (app, _temp_dir, _pool) = setup_test_application().await;

    let upload_request =
        build_multipart_upload_request("monte_cristo_large.epub", &fixture.bytes);
    let upload_response = app
        .clone()
        .oneshot(upload_request)
        .await
        .expect("Execute large upload request");

    assert_eq!(upload_response.status(), StatusCode::CREATED);
    let response_body_bytes = upload_response
        .into_body()
        .collect()
        .await
        .expect("Collect upload response body")
        .to_bytes();
    let summary: BookSummary = serde_json::from_slice(&response_body_bytes)
        .expect("Deserialize BookSummary from response");

    assert_eq!(summary.title, fixture.title);
    assert_eq!(summary.author_name, fixture.author);
    assert_eq!(summary.formats, vec![BookFormat::Epub]);

    let file_id = summary.file_ids[0];
    let download_request = Request::builder()
        .method("GET")
        .uri(format!("/api/books/{file_id}/download"))
        .body(Body::empty())
        .expect("Build download request");

    let download_response = app
        .clone()
        .oneshot(download_request)
        .await
        .expect("Execute download request");

    assert_eq!(download_response.status(), StatusCode::OK);
    let mut download_stream = download_response.into_body().into_data_stream();
    let mut downloaded_bytes = Vec::new();

    while let Some(chunk_result) = download_stream.next().await {
        let chunk = chunk_result.expect("Receive stream chunk");
        downloaded_bytes.extend_from_slice(&chunk);
    }

    assert_eq!(downloaded_bytes.len(), fixture.bytes.len());
    assert_eq!(downloaded_bytes, fixture.bytes);
}

