use crate::support::reader_fixtures::{
    epub_with_large_package, epub_with_lying_package, epub_with_spine_document, oversized_document,
    PACKAGE_CAP_EXCEEDED,
};
use crate::support::{minimal_epub, TestApp};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::sqlite::SqlitePoolOptions;
use std::io::Write;
use tempfile::tempdir;
use tower::ServiceExt;
use web::security::SecurityConfig;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

async fn create_mock_calibre_library(dir: &std::path::Path) -> std::path::PathBuf {
    let db_path = dir.join("metadata.db");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .unwrap();

    sqlx::query(
        r#"
        CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT NOT NULL, has_cover BOOL DEFAULT 0, series_index REAL NOT NULL DEFAULT 1.0, sort TEXT, pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00', uuid TEXT, timestamp TIMESTAMP);
        CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT);
        CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL);
        CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL);
        CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL);
        CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT);
        CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL);
        CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
        CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL);
        CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT);
        CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL);
        CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text TEXT NOT NULL);
        CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT NOT NULL, uncompressed_size INTEGER NOT NULL, name TEXT NOT NULL);
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Jules Verne')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (1, 'Vingt mille lieues sous les mers', 'Jules Verne/Vingt mille lieues (1)', 1)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (1, 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO comments (book, text) VALUES (1, '<p>Un voyage extraordinaire.</p>')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1234, 'Vingt mille lieues')").execute(&pool).await.unwrap();

    let book_dir = dir.join("Jules Verne/Vingt mille lieues (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(
        book_dir.join("Vingt mille lieues.epub"),
        minimal_epub(
            "Vingt mille lieues",
            "Jules Verne",
            "<html><body><p>Nautilus</p></body></html>",
        ),
    )
    .unwrap();
    std::fs::write(book_dir.join("cover.jpg"), b"mock cover data").unwrap();

    db_path
}

#[tokio::test]
async fn test_render_import_page_ssr() {
    let app = TestApp::builder().language("fr").build().await;

    let req_fr = Request::builder()
        .uri("/settings/import")
        .body(Body::empty())
        .unwrap();

    let res_fr = app.router.clone().oneshot(req_fr).await.unwrap();
    assert_eq!(res_fr.status(), StatusCode::OK);
    let html_fr = String::from_utf8(
        res_fr
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html_fr.contains("Importer une Bibliothèque Foxing"));
    assert!(html_fr.contains("/api/import/calibre/path"));
    assert!(html_fr.contains("/api/import/calibre/upload"));

    let req_en = Request::builder()
        .uri("/settings/import?lang=en")
        .body(Body::empty())
        .unwrap();

    let res_en = app.router.clone().oneshot(req_en).await.unwrap();
    assert_eq!(res_en.status(), StatusCode::OK);
    let html_en = String::from_utf8(
        res_en
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html_en.contains("Import a Foxing Library"));
    assert!(html_en.contains("Server Directory"));
}

#[tokio::test]
async fn test_import_from_path_json_and_html() {
    let calibre_tmp = tempdir().unwrap();
    create_mock_calibre_library(calibre_tmp.path()).await;
    let app = TestApp::builder()
        .language("fr")
        .security(SecurityConfig {
            import_root: Some(calibre_tmp.path().to_path_buf()),
            ..SecurityConfig::default()
        })
        .build()
        .await;

    let path_str = calibre_tmp.path().to_str().unwrap();
    let form_body = format!("path={}", path_str.replace(' ', "+"));

    let req_json = Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Body::from(form_body.clone()))
        .unwrap();

    let res_json = app.router.clone().oneshot(req_json).await.unwrap();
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

    let res_html = app.router.clone().oneshot(req_html).await.unwrap();
    assert_eq!(res_html.status(), StatusCode::OK);
    let html = String::from_utf8(
        res_html
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("Rapport d'importation"));
    assert!(html.contains("Livres ignorés (doublons)"));

    let empty_req = Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Body::from("path="))
        .unwrap();

    let empty_res = app.router.clone().oneshot(empty_req).await.unwrap();
    assert_eq!(empty_res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_import_from_upload_db_and_zip() {
    let app = TestApp::new().await;
    let calibre_tmp = tempdir().unwrap();
    let db_path = create_mock_calibre_library(calibre_tmp.path()).await;
    let db_bytes = std::fs::read(&db_path).unwrap();

    let boundary = "---------------------------boundary999";
    let mut db_multipart = Vec::new();
    db_multipart.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    db_multipart.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"metadata.db\"\r\n",
    );
    db_multipart.extend_from_slice(b"Content-Type: application/x-sqlite3\r\n\r\n");
    db_multipart.extend_from_slice(&db_bytes);
    db_multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let req_db = Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, "application/json")
        .body(Body::from(db_multipart))
        .unwrap();

    let res_db = app.router.clone().oneshot(req_db).await.unwrap();
    assert_eq!(res_db.status(), StatusCode::CREATED);
    let db_rep: Value =
        serde_json::from_slice(&res_db.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(db_rep["books_imported"], 0);
    assert_eq!(db_rep["books_skipped"], 1);

    let mut zip_buffer = Vec::new();
    {
        let mut zip = ZipWriter::new(std::io::Cursor::new(&mut zip_buffer));
        let options = SimpleFileOptions::default();

        zip.start_file("metadata.db", options).unwrap();
        zip.write_all(&db_bytes).unwrap();

        zip.start_file(
            "Jules Verne/Vingt mille lieues (1)/Vingt mille lieues.epub",
            options,
        )
        .unwrap();
        zip.write_all(&minimal_epub(
            "Vingt mille lieues",
            "Jules Verne",
            "<html><body><p>Nautilus</p></body></html>",
        ))
        .unwrap();

        zip.finish().unwrap();
    }

    let boundary2 = "---------------------------boundary888";
    let mut zip_multipart = Vec::new();
    zip_multipart.extend_from_slice(format!("--{boundary2}\r\n").as_bytes());
    zip_multipart.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"library.zip\"\r\n",
    );
    zip_multipart.extend_from_slice(b"Content-Type: application/zip\r\n\r\n");
    zip_multipart.extend_from_slice(&zip_buffer);
    zip_multipart.extend_from_slice(format!("\r\n--{boundary2}--\r\n").as_bytes());

    let req_zip = Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary2}"),
        )
        .header(header::ACCEPT, "application/json")
        .body(Body::from(zip_multipart))
        .unwrap();

    let res_zip = app.router.clone().oneshot(req_zip).await.unwrap();
    assert_eq!(res_zip.status(), StatusCode::CREATED);
    let zip_rep: Value =
        serde_json::from_slice(&res_zip.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(zip_rep["books_imported"], 1);
    assert_eq!(zip_rep["files_imported"], 1);
    assert_eq!(zip_rep["books_skipped"], 0);
}

fn path_import_request(path: &str) -> Request<Body> {
    Request::builder()
        .uri("/api/import/calibre/path")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Body::from(format!("path={path}")))
        .unwrap()
}

#[tokio::test]
async fn path_import_is_disabled_without_import_root() {
    let calibre_tmp = tempdir().unwrap();
    create_mock_calibre_library(calibre_tmp.path()).await;
    let app = TestApp::new().await;
    let response = app
        .router
        .clone()
        .oneshot(path_import_request(calibre_tmp.path().to_str().unwrap()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn path_import_cannot_escape_import_root() {
    let import_root = tempdir().unwrap();
    let outside = tempdir().unwrap();
    create_mock_calibre_library(outside.path()).await;
    std::os::unix::fs::symlink(outside.path(), import_root.path().join("linked")).unwrap();
    let app = TestApp::builder()
        .security(SecurityConfig {
            import_root: Some(import_root.path().to_path_buf()),
            ..SecurityConfig::default()
        })
        .build()
        .await;

    let traversal = format!(
        "{}/../{}",
        import_root.path().display(),
        outside.path().file_name().unwrap().to_str().unwrap()
    );
    for attempt in [
        outside.path().to_str().unwrap().to_string(),
        traversal,
        "linked".to_string(),
    ] {
        let response = app
            .router
            .clone()
            .oneshot(path_import_request(&attempt))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "escaped via {attempt}"
        );
    }
    assert!(app
        .state
        .search_books_use_case
        .execute(&domain::BookFilter::default(), None)
        .await
        .unwrap()
        .is_empty());
}

fn calibre_upload_request(file_name: &str, payload: &[u8], complete: bool) -> Request<Body> {
    let boundary = "calibre-upload-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/zip\r\n\r\n").as_bytes());
    body.extend_from_slice(payload);
    if complete {
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    }
    Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, "application/json")
        .body(Body::from(body))
        .unwrap()
}

fn archive_without_metadata() -> Vec<u8> {
    let mut buffer = Vec::new();
    {
        let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buffer));
        zip.start_file(
            "Some Author/Book (1)/Book.epub",
            SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"no calibre metadata here").unwrap();
        zip.finish().unwrap();
    }
    buffer
}

fn temp_upload_leftovers(app: &TestApp) -> Vec<std::path::PathBuf> {
    match std::fs::read_dir(app.dir.path().join("tmp")) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(_) => Vec::new(),
    }
}

#[tokio::test]
async fn archive_without_metadata_db_is_rejected_as_invalid_input() {
    let app = TestApp::new().await;

    let response = app
        .router
        .clone()
        .oneshot(calibre_upload_request(
            "library.zip",
            &archive_without_metadata(),
            true,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        temp_upload_leftovers(&app).is_empty(),
        "{:?}",
        temp_upload_leftovers(&app)
    );
}

#[tokio::test]
async fn interrupted_calibre_upload_is_a_client_error_without_leftovers() {
    let app = TestApp::new().await;
    let archive = archive_without_metadata();

    let response = app
        .router
        .clone()
        .oneshot(calibre_upload_request(
            "library.zip",
            &archive[..archive.len() / 2],
            false,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        temp_upload_leftovers(&app).is_empty(),
        "{:?}",
        temp_upload_leftovers(&app)
    );
}

fn negotiated_upload_request(file_name: &str, bytes: &[u8], accept: &str) -> Request<Body> {
    let boundary = "---------------------------boundary777";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .uri("/api/import/calibre/upload?lang=en")
        .method("POST")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, accept)
        .body(Body::from(body))
        .unwrap()
}

fn zipped_metadata(db_bytes: &[u8]) -> Vec<u8> {
    let mut buffer = Vec::new();
    let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buffer));
    zip.start_file("metadata.db", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(db_bytes).unwrap();
    zip.finish().unwrap();
    buffer
}

async fn sqlite_without_calibre_tables(dir: &std::path::Path) -> Vec<u8> {
    let db_path = dir.join("other.db");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .unwrap();
    sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    std::fs::read(db_path).unwrap()
}

fn assert_hides_internals(text: &str) {
    let lowered = text.to_lowercase();
    for leak in [
        "sqlite",
        "file is not a database",
        "no such table",
        "database error",
        "/tmp",
        "code: 26",
    ] {
        assert!(!lowered.contains(leak), "leaked {leak:?} in {text}");
    }
}

#[tokio::test]
async fn uploads_that_are_not_calibre_databases_are_rejected_as_bad_requests() {
    let app = TestApp::new().await;
    let scratch = tempdir().unwrap();
    let garbage: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    let foreign_sqlite = sqlite_without_calibre_tables(scratch.path()).await;
    let uploads = [
        ("metadata.db", garbage.clone()),
        ("library.zip", zipped_metadata(&garbage)),
        ("metadata.db", foreign_sqlite),
    ];

    for (file_name, bytes) in uploads {
        let api = app
            .router
            .clone()
            .oneshot(negotiated_upload_request(
                file_name,
                &bytes,
                "application/json",
            ))
            .await
            .unwrap();
        assert_eq!(api.status(), StatusCode::BAD_REQUEST, "{file_name}");
        let api_body =
            String::from_utf8(api.into_body().collect().await.unwrap().to_bytes().to_vec())
                .unwrap();
        assert_hides_internals(&api_body);

        let page = app
            .router
            .clone()
            .oneshot(negotiated_upload_request(file_name, &bytes, "text/html"))
            .await
            .unwrap();
        assert_eq!(page.status(), StatusCode::BAD_REQUEST, "{file_name}");
        let html = String::from_utf8(
            page.into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        assert!(html.contains("role=\"alert\""), "{html}");
        assert!(html.contains("Import failed"), "{html}");
        assert_hides_internals(&html);
    }
    assert!(app
        .state
        .search_books_use_case
        .execute(&domain::BookFilter::default(), None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn empty_import_forms_are_bad_requests_for_browsers() {
    let app = TestApp::new().await;

    let empty_path = Request::builder()
        .uri("/api/import/calibre/path?lang=en")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "text/html")
        .body(Body::from("path=+"))
        .unwrap();
    let response = app.router.clone().oneshot(empty_path).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = app
        .router
        .clone()
        .oneshot(negotiated_upload_request("metadata.db", b"", "text/html"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

async fn library_with_an_unreadable_and_a_readable_book(dir: &std::path::Path) {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!(
            "sqlite://{}?mode=rwc",
            dir.join("metadata.db").display()
        ))
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT NOT NULL, has_cover BOOL DEFAULT 0, series_index REAL NOT NULL DEFAULT 1.0, sort TEXT, pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00', uuid TEXT, timestamp TIMESTAMP)",
        "CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL)",
        "CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL)",
        "CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0)",
        "CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL)",
        "CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL)",
        "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL)",
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL)",
        "CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text TEXT NOT NULL)",
        "CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT NOT NULL, uncompressed_size INTEGER NOT NULL, name TEXT NOT NULL)",
        "INSERT INTO authors (id, name) VALUES (1, 'Spine Author')",
        "INSERT INTO books (id, title, path) VALUES (1, 'Oversized Spine', 'Spine Author/Oversized Spine (1)'), (2, 'Readable Book', 'Spine Author/Readable Book (2)')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 1)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Oversized Spine'), (2, 'EPUB', 1, 'Readable Book')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;
    let oversized_dir = dir.join("Spine Author/Oversized Spine (1)");
    std::fs::create_dir_all(&oversized_dir).unwrap();
    std::fs::write(
        oversized_dir.join("Oversized Spine.epub"),
        epub_with_spine_document("big.xml", "application/xhtml+xml", &oversized_document()),
    )
    .unwrap();
    let readable_dir = dir.join("Spine Author/Readable Book (2)");
    std::fs::create_dir_all(&readable_dir).unwrap();
    std::fs::write(
        readable_dir.join("Readable Book.epub"),
        minimal_epub(
            "Readable Book",
            "Spine Author",
            "<html><body><p>fine</p></body></html>",
        ),
    )
    .unwrap();
}

fn stored_epubs(dir: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in std::fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "epub")
            {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    found
}

#[tokio::test]
async fn calibre_import_skips_a_book_whose_spine_document_is_above_the_reader_cap() {
    let calibre_tmp = tempdir().unwrap();
    library_with_an_unreadable_and_a_readable_book(calibre_tmp.path()).await;
    let app = TestApp::builder()
        .file_database()
        .security(SecurityConfig {
            import_root: Some(calibre_tmp.path().to_path_buf()),
            ..SecurityConfig::default()
        })
        .build()
        .await;

    let response = app
        .router
        .clone()
        .oneshot(path_import_request(calibre_tmp.path().to_str().unwrap()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let report: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(report["books_imported"], 1, "{report}");
    assert_eq!(report["books_skipped"], 1, "{report}");
    let reason = report["errors"][0].as_str().unwrap();
    assert!(
        reason.contains("Oversized Spine")
            && reason.contains("OEBPS/big.xml")
            && reason.contains("16 MiB"),
        "{reason}"
    );
    assert!(
        !reason.contains(calibre_tmp.path().to_str().unwrap()),
        "{reason}"
    );
    assert_eq!(
        stored_epubs(&app.dir.path().join("library")),
        vec!["Readable Book.epub".to_string()]
    );
}

async fn zipped_library_with_package_probes() -> Vec<u8> {
    let staging = tempdir().unwrap();
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!(
            "sqlite://{}?mode=rwc",
            staging.path().join("metadata.db").display()
        ))
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT NOT NULL, has_cover BOOL DEFAULT 0, series_index REAL NOT NULL DEFAULT 1.0, sort TEXT, pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00', uuid TEXT, timestamp TIMESTAMP)",
        "CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL)",
        "CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL)",
        "CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0)",
        "CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL)",
        "CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL)",
        "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL)",
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL)",
        "CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text TEXT NOT NULL)",
        "CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT NOT NULL, uncompressed_size INTEGER NOT NULL, name TEXT NOT NULL)",
        "INSERT INTO authors (id, name) VALUES (1, 'Package Author')",
        "INSERT INTO books (id, title, path) VALUES (1, 'Lying Package', 'Package Author/Lying Package (1)'), (2, 'Huge Package', 'Package Author/Huge Package (2)'), (3, 'Broken Package', 'Package Author/Broken Package (3)'), (4, 'Readable Book', 'Package Author/Readable Book (4)')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 1), (3, 1), (4, 1)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Lying Package'), (2, 'EPUB', 1, 'Huge Package'), (3, 'EPUB', 1, 'Broken Package'), (4, 'EPUB', 1, 'Readable Book')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;
    let books = [
        ("Lying Package", epub_with_lying_package()),
        (
            "Huge Package",
            epub_with_large_package(PACKAGE_CAP_EXCEEDED),
        ),
        ("Broken Package", b"PK\x05\x06 not an epub".to_vec()),
        (
            "Readable Book",
            minimal_epub(
                "Readable Book",
                "Package Author",
                "<html><body><p>fine</p></body></html>",
            ),
        ),
    ];
    let mut buffer = Vec::new();
    let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buffer));
    zip.start_file("metadata.db", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&std::fs::read(staging.path().join("metadata.db")).unwrap())
        .unwrap();
    for (index, (title, epub)) in books.iter().enumerate() {
        zip.start_file(
            format!("Package Author/{title} ({})/{title}.epub", index + 1),
            SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(epub).unwrap();
    }
    zip.finish().unwrap();
    buffer
}

#[tokio::test]
async fn library_upload_skips_epubs_whose_package_cannot_be_read_within_bounds() {
    let app = TestApp::builder().file_database().build().await;
    let library = zipped_library_with_package_probes().await;

    let response = app
        .router
        .clone()
        .oneshot(calibre_upload_request("library.zip", &library, true))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let report: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(report["books_imported"], 1, "{report}");
    assert_eq!(report["books_skipped"], 3, "{report}");
    let reasons = report["errors"].to_string();
    for title in ["Lying Package", "Huge Package", "Broken Package"] {
        assert!(reasons.contains(title), "{title}: {reasons}");
    }
    assert!(
        reasons.contains("OEBPS/content.opf") && reasons.contains("4 MiB"),
        "{reasons}"
    );
    assert_eq!(
        stored_epubs(&app.dir.path().join("library")),
        vec!["Readable Book.epub".to_string()]
    );
}

async fn library_with_malformed_rows(dir: &std::path::Path) {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!(
            "sqlite://{}?mode=rwc",
            dir.join("metadata.db").display()
        ))
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT, path TEXT, has_cover BOOL DEFAULT 0, series_index REAL NOT NULL DEFAULT 1.0, sort TEXT, pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00', uuid TEXT, timestamp TIMESTAMP)",
        "CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL)",
        "CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL)",
        "CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0)",
        "CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL)",
        "CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL)",
        "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL)",
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)",
        "CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL)",
        "CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text)",
        "CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT, uncompressed_size INTEGER NOT NULL, name TEXT)",
        "INSERT INTO authors (id, name) VALUES (1, 'Malformed Author')",
        "INSERT INTO books (id, title, path) VALUES (1, 'Readable Book', 'Malformed Author/Readable Book (1)'), (2, NULL, 'Malformed Author/No Title (2)'), (3, 'No Path', NULL), (4, 'Blob Comment', 'Malformed Author/Blob Comment (4)'), (5, 'No Format', 'Malformed Author/No Format (5)')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 1), (3, 1), (4, 1), (5, 1)",
        "INSERT INTO comments (book, text) VALUES (4, X'00FF10')",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Readable Book'), (2, 'EPUB', 1, 'No Title'), (4, 'EPUB', 1, 'Blob Comment'), (5, NULL, 1, 'No Format')",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    pool.close().await;
    for (folder, title) in [
        ("Readable Book (1)", "Readable Book"),
        ("No Title (2)", "No Title"),
        ("Blob Comment (4)", "Blob Comment"),
        ("No Format (5)", "No Format"),
    ] {
        let book_dir = dir.join("Malformed Author").join(folder);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(
            book_dir.join(format!("{title}.epub")),
            minimal_epub(
                title,
                "Malformed Author",
                "<html><body><p>fine</p></body></html>",
            ),
        )
        .unwrap();
    }
}

fn zipped_folder(dir: &std::path::Path) -> Vec<u8> {
    let mut buffer = Vec::new();
    let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buffer));
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in std::fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().to_string_lossy();
                zip.start_file(name, SimpleFileOptions::default()).unwrap();
                zip.write_all(&std::fs::read(&path).unwrap()).unwrap();
            }
        }
    }
    zip.finish().unwrap();
    buffer
}

fn library_folders(dir: &std::path::Path) -> Vec<String> {
    let library = dir.join("library");
    let mut found = Vec::new();
    let mut pending = vec![library.clone()];
    while let Some(current) = pending.pop() {
        for entry in std::fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.push(path.strip_prefix(&library).unwrap().display().to_string());
                pending.push(path);
            }
        }
    }
    found.sort();
    found
}

fn assert_malformed_rows_report(report: &Value) {
    assert_eq!(report["books_imported"], 1, "{report}");
    assert_eq!(report["books_skipped"], 4, "{report}");
    let reasons = report["errors"].to_string();
    for expected in [
        "Book ID 2: its title is missing",
        "Book ID 3 ('No Path'): its folder is missing",
        "Book ID 4 ('Blob Comment'): its description",
        "Book ID 5 ('No Format'): a format entry is missing or not text",
    ] {
        assert!(reasons.contains(expected), "{expected}: {reasons}");
    }
    assert_hides_internals(&reasons);
}

fn assert_only_the_readable_book_is_stored(app: &TestApp) {
    assert_eq!(
        stored_epubs(&app.dir.path().join("library")),
        vec!["Readable Book.epub".to_string()]
    );
    let folders = library_folders(app.dir.path());
    assert_eq!(folders.len(), 2, "{folders:?}");
    assert_eq!(folders[0], "Malformed Author", "{folders:?}");
    assert!(
        folders[1].starts_with("Malformed Author/Readable Book"),
        "{folders:?}"
    );
    assert!(
        temp_upload_leftovers(app).is_empty(),
        "{:?}",
        temp_upload_leftovers(app)
    );
}

#[tokio::test]
async fn library_upload_skips_malformed_rows_with_a_reason_and_leaves_nothing_behind() {
    let staging = tempdir().unwrap();
    library_with_malformed_rows(staging.path()).await;
    let library = zipped_folder(staging.path());
    let app = TestApp::builder().file_database().build().await;

    let response = app
        .router
        .clone()
        .oneshot(calibre_upload_request("library.zip", &library, true))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let report: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_malformed_rows_report(&report);
    assert_only_the_readable_book_is_stored(&app);
}

#[tokio::test]
async fn library_upload_from_a_browser_shows_the_success_page_for_malformed_rows() {
    let staging = tempdir().unwrap();
    library_with_malformed_rows(staging.path()).await;
    let library = zipped_folder(staging.path());
    let app = TestApp::builder().file_database().build().await;

    let response = app
        .router
        .clone()
        .oneshot(negotiated_upload_request(
            "library.zip",
            &library,
            "text/html,application/xhtml+xml",
        ))
        .await
        .unwrap();

    assert!(
        response.status().is_success() || response.status().is_redirection(),
        "{}",
        response.status()
    );
    let html = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert_hides_internals(&html);
    assert_only_the_readable_book_is_stored(&app);
}

#[tokio::test]
async fn path_import_skips_malformed_rows_with_a_reason_and_leaves_nothing_behind() {
    let calibre_tmp = tempdir().unwrap();
    library_with_malformed_rows(calibre_tmp.path()).await;
    let app = TestApp::builder()
        .file_database()
        .security(SecurityConfig {
            import_root: Some(calibre_tmp.path().to_path_buf()),
            ..SecurityConfig::default()
        })
        .build()
        .await;

    let response = app
        .router
        .clone()
        .oneshot(path_import_request(calibre_tmp.path().to_str().unwrap()))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let report: Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_malformed_rows_report(&report);
    assert_only_the_readable_book_is_stored(&app);
}
