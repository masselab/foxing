use domain::{
    AuthorRepository, BookFilter, BookFormat, BookRepository, BookSortOrder,
    CalibreLibraryImporter, LanguageCode, LibraryUnitOfWork, MAX_TAG_CHARS,
};
use infrastructure::import::SqliteCalibreImporter;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteLibraryUnitOfWork,
};
use infrastructure::storage::LocalFileStorage;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::AssertSqlSafe;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

async fn setup_mock_calibre_db(db_path: &std::path::Path) -> sqlx::SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!("sqlite://{}?mode=rwc", db_path.display()))
        .await
        .expect("Create mock calibre db");

    sqlx::query(
        r#"
        CREATE TABLE books (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            path TEXT NOT NULL,
            has_cover BOOL DEFAULT 0,
            series_index REAL NOT NULL DEFAULT 1.0,
            sort TEXT,
            pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00',
            uuid TEXT,
            timestamp TIMESTAMP
        );
        CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT);
        CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL);
        CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL);
        CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL);
        CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT);
        CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL);
        CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
        CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL);
        CREATE TABLE authors (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            sort TEXT
        );
        CREATE TABLE books_authors_link (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            book INTEGER NOT NULL,
            author INTEGER NOT NULL
        );
        CREATE TABLE comments (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            book INTEGER NOT NULL,
            text TEXT NOT NULL
        );
        CREATE TABLE data (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            book INTEGER NOT NULL,
            format TEXT NOT NULL,
            uncompressed_size INTEGER NOT NULL,
            name TEXT NOT NULL
        );
        "#,
    )
    .execute(&pool)
    .await
    .expect("Create calibre schema");

    pool
}

#[tokio::test]
async fn test_calibre_import_from_path_and_idempotency() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let file_repo = Arc::new(SqliteBookFileRepository::new(app_pool.clone()));

    let app_storage_dir = tempdir().unwrap();
    let file_storage = Arc::new(LocalFileStorage::new(app_storage_dir.path()));

    let calibre_dir = tempdir().unwrap();
    let calibre_db_path = calibre_dir.path().join("metadata.db");
    let calibre_pool = setup_mock_calibre_db(&calibre_db_path).await;

    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'J. R. R. Tolkien')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO authors (id, name) VALUES (2, 'Robert C. Martin')")
        .execute(&calibre_pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (1, 'The Hobbit', 'J. R. R. Tolkien/The Hobbit (1)', 1)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (1, 1)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO comments (book, text) VALUES (1, '<p>A classic fantasy novel.</p>')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1024, 'The Hobbit - Tolkien')")
        .execute(&calibre_pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (2, 'Clean Code', 'Robert C. Martin/Clean Code (2)', 0)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (2, 2)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO data (book, format, uncompressed_size, name) VALUES (2, 'PDF', 2048, 'Clean Code')")
        .execute(&calibre_pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (3, 'Ghost Book', 'None/Ghost Book (3)', 0)")
        .execute(&calibre_pool)
        .await
        .unwrap();

    let book1_dir = calibre_dir.path().join("J. R. R. Tolkien/The Hobbit (1)");
    std::fs::create_dir_all(&book1_dir).unwrap();
    std::fs::write(
        book1_dir.join("The Hobbit - Tolkien.epub"),
        package_epub("The Hobbit", 0),
    )
    .unwrap();
    std::fs::write(book1_dir.join("cover.jpg"), b"dummy cover content").unwrap();

    let book2_dir = calibre_dir.path().join("Robert C. Martin/Clean Code (2)");
    std::fs::create_dir_all(&book2_dir).unwrap();
    std::fs::write(book2_dir.join("Clean Code.pdf"), b"dummy pdf content").unwrap();

    let importer = SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone())),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    );

    let report = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(report.books_imported, 2);
    assert_eq!(report.authors_imported, 2);
    assert_eq!(report.files_imported, 2);
    assert_eq!(report.books_skipped, 1);
    assert_eq!(report.errors.len(), 1);

    let summaries = book_repo.list_summaries().await.unwrap();
    assert_eq!(summaries.len(), 2);

    let hobbit = summaries.iter().find(|b| b.title == "The Hobbit").unwrap();
    assert_eq!(hobbit.byline(), "J. R. R. Tolkien");
    assert_eq!(
        hobbit.description.as_deref(),
        Some("A classic fantasy novel.")
    );
    assert!(hobbit.cover_path.is_some());
    assert_eq!(hobbit.formats, vec![BookFormat::Epub]);

    let clean_code = summaries.iter().find(|b| b.title == "Clean Code").unwrap();
    assert_eq!(clean_code.byline(), "Robert C. Martin");
    assert_eq!(clean_code.formats, vec![BookFormat::Pdf]);

    let report_reimport = importer.import_from_path(calibre_dir.path()).await.unwrap();
    assert_eq!(report_reimport.books_imported, 0);
    assert_eq!(report_reimport.books_updated, 2);
    assert_eq!(report_reimport.books_skipped, 1);
    assert_eq!(book_repo.list_summaries().await.unwrap().len(), 2);
}

#[tokio::test]
async fn test_calibre_import_from_archive() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let file_repo = Arc::new(SqliteBookFileRepository::new(app_pool.clone()));

    let app_storage_dir = tempdir().unwrap();
    let file_storage = Arc::new(LocalFileStorage::new(app_storage_dir.path()));

    let staging_dir = tempdir().unwrap();
    let calibre_db_path = staging_dir.path().join("metadata.db");
    let calibre_pool = setup_mock_calibre_db(&calibre_db_path).await;

    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Mary Shelley')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (1, 'Frankenstein', 'Mary Shelley/Frankenstein (1)', 0)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (1, 1)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 500, 'Frankenstein')")
        .execute(&calibre_pool)
        .await
        .unwrap();

    let book_dir = staging_dir.path().join("Mary Shelley/Frankenstein (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(
        book_dir.join("Frankenstein.epub"),
        package_epub("Frankenstein", 0),
    )
    .unwrap();

    let mut zip_buffer = Vec::new();
    {
        let mut zip = ZipWriter::new(std::io::Cursor::new(&mut zip_buffer));
        let options = SimpleFileOptions::default();

        zip.start_file("metadata.db", options).unwrap();
        let db_bytes = std::fs::read(&calibre_db_path).unwrap();
        zip.write_all(&db_bytes).unwrap();

        zip.start_file("Mary Shelley/Frankenstein (1)/Frankenstein.epub", options)
            .unwrap();
        zip.write_all(&package_epub("Frankenstein", 0)).unwrap();

        zip.finish().unwrap();
    }

    let importer = SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone())),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    );

    let upload_dir = tempdir().unwrap();
    let uploaded_archive = upload_dir.path().join("upload.bin");
    std::fs::write(&uploaded_archive, &zip_buffer).unwrap();
    let report = importer
        .import_from_upload(&uploaded_archive, false)
        .await
        .unwrap();

    assert_eq!(report.books_imported, 1);
    assert_eq!(report.authors_imported, 1);
    assert_eq!(report.files_imported, 1);
    assert_eq!(report.books_skipped, 0);

    let summaries = book_repo.list_summaries().await.unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].title, "Frankenstein");
    assert_eq!(summaries[0].byline(), "Mary Shelley");
}

#[tokio::test]
async fn test_calibre_import_from_db_file() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let author_repo = Arc::new(SqliteAuthorRepository::new(app_pool.clone()));
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let file_repo = Arc::new(SqliteBookFileRepository::new(app_pool.clone()));

    let app_storage_dir = tempdir().unwrap();
    let file_storage = Arc::new(LocalFileStorage::new(app_storage_dir.path()));

    let staging_dir = tempdir().unwrap();
    let calibre_db_path = staging_dir.path().join("metadata.db");
    let calibre_pool = setup_mock_calibre_db(&calibre_db_path).await;

    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Bram Stoker')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books (id, title, path, has_cover) VALUES (1, 'Dracula', 'Bram Stoker/Dracula (1)', 0)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (1, 1)")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO comments (book, text) VALUES (1, 'Gothic horror novel')")
        .execute(&calibre_pool)
        .await
        .unwrap();

    calibre_pool.close().await;

    let importer = SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone())),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    );

    let report = importer
        .import_from_upload(&calibre_db_path, false)
        .await
        .unwrap();

    assert_eq!(report.books_imported, 0);
    assert_eq!(report.authors_imported, 0);
    assert_eq!(report.files_imported, 0);
    assert_eq!(report.books_skipped, 1);
    assert!(
        report.errors[0].contains("no importable EPUB/PDF file"),
        "{:?}",
        report.errors
    );

    assert!(book_repo.list_summaries().await.unwrap().is_empty());
    assert!(author_repo.list_all().await.unwrap().is_empty());
    assert!(
        !app_storage_dir.path().join("library/Bram Stoker").exists(),
        "a skipped book must not leave its author directory behind"
    );
}

fn importer_for(pool: &sqlx::SqlitePool, storage_root: &std::path::Path) -> SqliteCalibreImporter {
    SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(pool.clone())),
        Arc::new(SqliteBookRepository::new(pool.clone())),
        Arc::new(SqliteBookFileRepository::new(pool.clone())),
        Arc::new(LocalFileStorage::new(storage_root)),
    )
}

fn files_under(root: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    found.sort();
    found
}

#[tokio::test]
async fn duplicate_format_of_an_imported_book_leaves_no_untracked_file() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name) VALUES (1, 'First Author'), (2, 'Second Author')",
        "INSERT INTO books (id, title, path) VALUES (1, 'First', 'First Author/First (1)'), (2, 'Second', 'Second Author/Second (2)')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 2)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'First'), (2, 'EPUB', 1, 'Second'), (2, 'PDF', 1, 'Second')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    calibre_pool.close().await;
    let shared_epub = package_epub("Identical", 0);
    let first = calibre_dir.path().join("First Author/First (1)");
    let second = calibre_dir.path().join("Second Author/Second (2)");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(first.join("First.epub"), &shared_epub).unwrap();
    std::fs::write(second.join("Second.epub"), &shared_epub).unwrap();
    std::fs::write(second.join("Second.pdf"), b"%PDF-1.4 distinct").unwrap();

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 2, "{report:?}");
    let mut registered: Vec<String> = sqlx::query_scalar("SELECT file_path FROM book_files")
        .fetch_all(&app_pool)
        .await
        .unwrap();
    registered.sort();
    assert_eq!(files_under(storage_dir.path()), registered);
}

#[tokio::test]
async fn archive_without_metadata_is_a_validation_error_and_leaves_no_trace() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let upload_dir = tempdir().unwrap();
    let archive_path = upload_dir.path().join("library.zip");
    let mut zip = ZipWriter::new(std::fs::File::create(&archive_path).unwrap());
    zip.start_file(
        "Some Author/Book (1)/Book.epub",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"not a calibre library").unwrap();
    zip.finish().unwrap();

    let outcome = importer_for(&app_pool, storage_dir.path())
        .import_from_upload(&archive_path, true)
        .await;

    assert!(
        matches!(outcome, Err(domain::DomainError::ValidationError(_))),
        "{outcome:?}"
    );
    assert!(files_under(storage_dir.path()).is_empty());
}

async fn crafted_calibre_db(db_path: &std::path::Path, books: &[(i64, &str, &str)]) {
    let calibre_pool = setup_mock_calibre_db(db_path).await;
    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Escape Author')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    for (id, path, data_name) in books {
        sqlx::query("INSERT INTO books (id, title, path) VALUES (?, ?, ?)")
            .bind(id)
            .bind(format!("Escape {id}"))
            .bind(path)
            .execute(&calibre_pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO books_authors_link (book, author) VALUES (?, 1)")
            .bind(id)
            .execute(&calibre_pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO data (book, format, uncompressed_size, name) VALUES (?, 'EPUB', 1, ?)",
        )
        .bind(id)
        .bind(data_name)
        .execute(&calibre_pool)
        .await
        .unwrap();
    }
    calibre_pool.close().await;
}

fn plant_secret(dir: &std::path::Path, stem: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join(format!("{stem}.epub")),
        format!("secret epub {stem}"),
    )
    .unwrap();
    std::fs::write(dir.join("cover.jpg"), format!("secret cover {stem}")).unwrap();
}

fn assert_nothing_escaped(
    report: &domain::CalibreImportReport,
    storage_root: &std::path::Path,
    secret_root: &std::path::Path,
) {
    assert_eq!(report.books_imported, 0, "{report:?}");
    assert_eq!(report.files_imported, 0, "{report:?}");
    assert!(!report.errors.is_empty(), "{report:?}");
    let leaked_path = secret_root.display().to_string();
    assert!(
        report
            .errors
            .iter()
            .all(|error| !error.contains(&leaked_path) && !error.contains("/tmp")),
        "{report:?}"
    );
    let library = storage_root.join("library");
    assert!(
        !library.exists() || files_under(&library).is_empty(),
        "{:?}",
        files_under(storage_root)
    );
}

#[tokio::test]
async fn uploaded_database_with_absolute_book_path_imports_nothing_from_outside() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let secret_dir = tempdir().unwrap();
    plant_secret(secret_dir.path(), "secret");
    let upload_dir = tempdir().unwrap();
    let uploaded_db = upload_dir.path().join("metadata.db");
    let absolute = secret_dir.path().display().to_string();
    crafted_calibre_db(&uploaded_db, &[(1, &absolute, "secret")]).await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_upload(&uploaded_db, false)
        .await
        .unwrap();

    assert_nothing_escaped(&report, storage_dir.path(), secret_dir.path());
}

#[tokio::test]
async fn calibre_paths_with_parent_segments_import_nothing_from_outside() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let outer = tempdir().unwrap();
    let calibre_dir = outer.path().join("Calibre Library");
    std::fs::create_dir_all(calibre_dir.join("Escape Author/Inside (3)")).unwrap();
    plant_secret(&outer.path().join("secret"), "first");
    plant_secret(&outer.path().join("secret"), "second");
    plant_secret(&outer.path().join("Escape Author/Inside (3)"), "nested");
    crafted_calibre_db(
        &calibre_dir.join("metadata.db"),
        &[
            (1, "../secret", "first"),
            (2, "Escape Author/../../secret", "second"),
            (
                3,
                "Escape Author/Inside (3)",
                "../../../Escape Author/Inside (3)/nested",
            ),
        ],
    )
    .await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(&calibre_dir)
        .await
        .unwrap();

    assert_nothing_escaped(&report, storage_dir.path(), outer.path());
}

#[tokio::test]
async fn symlinks_inside_a_calibre_library_cannot_reach_outside_files() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let secret_dir = tempdir().unwrap();
    plant_secret(secret_dir.path(), "secret");
    plant_secret(secret_dir.path(), "other");
    let calibre_dir = tempdir().unwrap();
    let book_dir = calibre_dir.path().join("Escape Author/Linked (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::os::unix::fs::symlink(
        secret_dir.path().join("secret.epub"),
        book_dir.join("Linked.epub"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        secret_dir.path(),
        calibre_dir.path().join("Escape Author/Folder (2)"),
    )
    .unwrap();
    crafted_calibre_db(
        &calibre_dir.path().join("metadata.db"),
        &[
            (1, "Escape Author/Linked (1)", "Linked"),
            (2, "Escape Author/Folder (2)", "other"),
        ],
    )
    .await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_nothing_escaped(&report, storage_dir.path(), secret_dir.path());
}

#[tokio::test]
async fn calibre_comment_with_a_control_character_imports_with_a_space() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name) VALUES (1, 'Comment Author')",
        "INSERT INTO books (id, title, path) VALUES (1, 'Form Feed Comment', 'Comment Author/Form Feed Comment (1)')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1)",
        "INSERT INTO comments (book, text) VALUES (1, '<p>Page' || char(12) || 'Break' || char(1) || 'Here</p>')",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Form Feed Comment')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    calibre_pool.close().await;
    let book_dir = calibre_dir
        .path()
        .join("Comment Author/Form Feed Comment (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(
        book_dir.join("Form Feed Comment.epub"),
        package_epub("Form Feed Comment", 0),
    )
    .unwrap();

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 1, "{report:?}");
    let description: String =
        sqlx::query_scalar("SELECT description FROM books WHERE title = 'Form Feed Comment'")
            .fetch_one(&app_pool)
            .await
            .unwrap();
    assert_eq!(description, "Page Break Here");
}

#[tokio::test]
async fn oversized_cover_skips_its_book_with_a_reason_and_leaves_nothing_behind() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let app_storage_dir = tempdir().unwrap();
    let file_storage = Arc::new(LocalFileStorage::new(app_storage_dir.path()));

    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name) VALUES (1, 'Cover Author')",
        "INSERT INTO books (id, title, path, has_cover) VALUES (1, 'Huge Cover', 'Cover Author/Huge Cover (1)', 1)",
        "INSERT INTO books (id, title, path, has_cover) VALUES (2, 'Small Cover', 'Cover Author/Small Cover (2)', 1)",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1)",
        "INSERT INTO books_authors_link (book, author) VALUES (2, 1)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'PDF', 10, 'Huge Cover')",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (2, 'PDF', 10, 'Small Cover')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    let huge_dir = calibre_dir.path().join("Cover Author/Huge Cover (1)");
    std::fs::create_dir_all(&huge_dir).unwrap();
    std::fs::write(huge_dir.join("Huge Cover.pdf"), b"%PDF-1.4 huge cover book").unwrap();
    std::fs::File::create(huge_dir.join("cover.jpg"))
        .unwrap()
        .set_len(20 * 1024 * 1024 + 1)
        .unwrap();
    let small_dir = calibre_dir.path().join("Cover Author/Small Cover (2)");
    std::fs::create_dir_all(&small_dir).unwrap();
    std::fs::write(
        small_dir.join("Small Cover.pdf"),
        b"%PDF-1.4 small cover book",
    )
    .unwrap();
    let small_cover: Vec<u8> = (0..=255u8).cycle().take(300_000).collect();
    std::fs::write(small_dir.join("cover.jpg"), &small_cover).unwrap();

    let importer = SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone())),
        book_repo.clone(),
        Arc::new(SqliteBookFileRepository::new(app_pool.clone())),
        file_storage.clone(),
    );

    let report = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(report.books_imported, 1, "{:?}", report.errors);
    assert_eq!(report.books_skipped, 1);
    assert_eq!(report.errors.len(), 1);
    assert!(
        report.errors[0].contains("Huge Cover") && report.errors[0].contains("limited to 20 MiB"),
        "{:?}",
        report.errors
    );
    let summaries = book_repo.list_summaries().await.unwrap();
    assert_eq!(summaries.len(), 1);
    let cover_path = summaries[0].cover_path.clone().unwrap();
    assert_eq!(
        std::fs::read(app_storage_dir.path().join(cover_path)).unwrap(),
        small_cover
    );
    assert!(!app_storage_dir
        .path()
        .join("library/Cover Author/Huge Cover")
        .exists());
}

const PACKAGE_CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

fn package_document(title: &str, padding_bytes: usize) -> Vec<u8> {
    let mut opf = br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">"#.to_vec();
    opf.resize(opf.len() + padding_bytes, b' ');
    opf.extend_from_slice(format!(r#"<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Package Author</dc:creator><dc:identifier id="id">{title}</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).as_bytes());
    opf
}

fn epub_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in entries {
        writer.start_file(*name, deflated).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[tokio::test]
async fn calibre_import_keeps_every_author_in_calibre_order_with_sort_names() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let author_repo = SqliteAuthorRepository::new(app_pool.clone());
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name, sort) VALUES (1, 'Neil Gaiman', 'Gaiman, Neil')",
        "INSERT INTO authors (id, name, sort) VALUES (2, 'Terry Pratchett', 'Pratchett, Terry')",
        "INSERT INTO authors (id, name, sort) VALUES (3, 'Strugatsky| Arkady', NULL)",
        "INSERT INTO books (id, title, path) VALUES (1, 'Good Omens', 'Terry Pratchett/Good Omens (1)')",
        "INSERT INTO books_authors_link (id, book, author) VALUES (10, 1, 2)",
        "INSERT INTO books_authors_link (id, book, author) VALUES (11, 1, 1)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Good Omens')",
        "INSERT INTO books (id, title, path) VALUES (2, 'Roadside Picnic', 'Strugatsky/Roadside Picnic (2)')",
        "INSERT INTO books_authors_link (id, book, author) VALUES (12, 2, 3)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (2, 'EPUB', 1, 'Roadside Picnic')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    for (folder, title) in [
        ("Terry Pratchett/Good Omens (1)", "Good Omens"),
        ("Strugatsky/Roadside Picnic (2)", "Roadside Picnic"),
    ] {
        let book_dir = calibre_dir.path().join(folder);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(
            book_dir.join(format!("{title}.epub")),
            package_epub(title, 0),
        )
        .unwrap();
    }
    let importer = SqliteCalibreImporter::new(
        Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone())),
        book_repo.clone(),
        Arc::new(SqliteBookFileRepository::new(app_pool.clone())),
        Arc::new(LocalFileStorage::new(storage_dir.path())),
    );

    let report = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(report.books_imported, 2, "{:?}", report.errors);
    assert_eq!(report.authors_imported, 3);
    let summaries = book_repo.list_summaries().await.unwrap();
    let omens = summaries.iter().find(|b| b.title == "Good Omens").unwrap();
    assert_eq!(omens.byline(), "Terry Pratchett & Neil Gaiman");
    let sort_names: Vec<&str> = omens
        .contributors
        .iter()
        .map(|contributor| contributor.author.sort_name.as_str())
        .collect();
    assert_eq!(sort_names, ["Pratchett, Terry", "Gaiman, Neil"]);
    let picnic = summaries
        .iter()
        .find(|b| b.title == "Roadside Picnic")
        .unwrap();
    assert_eq!(picnic.byline(), "Strugatsky, Arkady");
    assert_eq!(author_repo.list_all().await.unwrap().len(), 3);

    let by_author = book_repo
        .search_with_filter(
            &BookFilter {
                text: Some("Gaiman".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::AuthorAsc,
        )
        .await
        .unwrap();
    assert_eq!(by_author.len(), 1);
    let sorted: Vec<String> = book_repo
        .search_with_filter(&BookFilter::default(), BookSortOrder::AuthorAsc)
        .await
        .unwrap()
        .into_iter()
        .map(|book| book.title)
        .collect();
    assert_eq!(sorted, ["Good Omens", "Roadside Picnic"]);

    let again = importer.import_from_path(calibre_dir.path()).await.unwrap();
    assert_eq!(again.books_imported, 0);
    assert_eq!(again.books_updated, 2);
    assert_eq!(again.books_skipped, 0);
}

fn package_epub(title: &str, padding_bytes: usize) -> Vec<u8> {
    epub_entries(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", PACKAGE_CONTAINER.as_bytes()),
        ("OEBPS/content.opf", &package_document(title, padding_bytes)),
        (
            "OEBPS/ch1.xhtml",
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>x</p></body></html>",
        ),
    ])
}

fn understate_entry_size(mut epub: Vec<u8>, entry_name: &str, declared: u32) -> Vec<u8> {
    let headers = [
        (*b"PK\x03\x04", 26usize, 30usize, 22usize),
        (*b"PK\x01\x02", 28, 46, 24),
    ];
    for (signature, name_length_offset, name_offset, size_offset) in headers {
        let offsets: Vec<usize> = epub
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == signature)
            .map(|(offset, _)| offset)
            .collect();
        for offset in offsets {
            let length_field = offset + name_length_offset;
            let name_length =
                u16::from_le_bytes([epub[length_field], epub[length_field + 1]]) as usize;
            let name_start = offset + name_offset;
            if epub.get(name_start..name_start + name_length) == Some(entry_name.as_bytes()) {
                let size_field = offset + size_offset;
                epub[size_field..size_field + 4].copy_from_slice(&declared.to_le_bytes());
            }
        }
    }
    epub
}

async fn calibre_library_of(dir: &std::path::Path, books: &[(&str, Vec<u8>)]) {
    let calibre_pool = setup_mock_calibre_db(&dir.join("metadata.db")).await;
    sqlx::query("INSERT INTO authors (id, name) VALUES (1, 'Package Author')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    for (index, (title, epub)) in books.iter().enumerate() {
        let id = index as i64 + 1;
        let relative_dir = format!("Package Author/{title} ({id})");
        for statement in [
            "INSERT INTO books (id, title, path) VALUES (?, ?, ?)",
            "INSERT INTO books_authors_link (book, author) VALUES (?, 1)",
            "INSERT INTO data (book, format, uncompressed_size, name) VALUES (?, 'EPUB', 1, ?)",
        ] {
            let query = sqlx::query(statement).bind(id);
            let query = match statement.matches('?').count() {
                3 => query.bind(*title).bind(&relative_dir),
                2 => query.bind(*title),
                _ => query,
            };
            query.execute(&calibre_pool).await.unwrap();
        }
        let book_dir = dir.join(&relative_dir);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(book_dir.join(format!("{title}.epub")), epub).unwrap();
    }
    calibre_pool.close().await;
}

#[tokio::test]
async fn epubs_with_unreadable_package_files_are_skipped_with_a_reason_and_leave_nothing_behind() {
    let app_dir = tempdir().unwrap();
    let app_pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        app_dir.path().join("app.db").display()
    ))
    .await
    .unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let five_mib = 5 * 1024 * 1024;
    let lying_package = understate_entry_size(
        package_epub("Lying Package", 8 * 1024 * 1024),
        "OEBPS/content.opf",
        1000,
    );
    let broken = epub_entries(&[
        ("mimetype", b"application/epub+zip"),
        ("OEBPS/ch1.xhtml", b"<html/>"),
    ]);
    calibre_library_of(
        calibre_dir.path(),
        &[
            ("Readable Package", package_epub("Readable Package", 0)),
            ("Lying Package", lying_package),
            ("Huge Package", package_epub("Huge Package", five_mib)),
            ("Broken Package", broken),
        ],
    )
    .await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 1, "{report:?}");
    assert_eq!(report.books_skipped, 3, "{report:?}");
    for title in ["Lying Package", "Huge Package", "Broken Package"] {
        assert!(
            report.errors.iter().any(|reason| reason.contains(title)),
            "{title}: {report:?}"
        );
    }
    assert!(
        report
            .errors
            .iter()
            .any(|reason| reason.contains("OEBPS/content.opf") && reason.contains("4 MiB")),
        "{report:?}"
    );
    assert_eq!(
        files_under(&storage_dir.path().join("library")),
        vec!["Package Author/Readable Package/Readable Package.epub".to_string()]
    );
}

#[tokio::test]
async fn an_epub_with_malformed_package_xml_is_skipped_with_an_xml_reason() {
    let app_dir = tempdir().unwrap();
    let app_pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        app_dir.path().join("app.db").display()
    ))
    .await
    .unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let truncated_spine = String::from_utf8(package_document("Bad Spine", 0))
        .unwrap()
        .replace("</spine>", r#"<itemref idref="ch1" linear="no&"/></spine>"#);
    let bad_spine = epub_entries(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", PACKAGE_CONTAINER.as_bytes()),
        ("OEBPS/content.opf", truncated_spine.as_bytes()),
        (
            "OEBPS/ch1.xhtml",
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>x</p></body></html>",
        ),
    ]);
    calibre_library_of(calibre_dir.path(), &[("Bad Spine", bad_spine)]).await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 0, "{report:?}");
    assert_eq!(report.books_skipped, 1, "{report:?}");
    assert!(
        report.errors.iter().any(|reason| reason.contains("Bad Spine") && reason.contains("is not well-formed XML")),
        "{report:?}"
    );
    assert!(files_under(&storage_dir.path().join("library")).is_empty());
}

#[tokio::test]
async fn books_with_text_above_the_length_limits_are_skipped_without_echoing_the_text() {
    let app_dir = tempdir().unwrap();
    let app_pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        app_dir.path().join("app.db").display()
    ))
    .await
    .unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    calibre_library_of(
        calibre_dir.path(),
        &[
            ("Within Limits", package_epub("Within Limits", 0)),
            ("Long Title", package_epub("Long Title", 0)),
            ("Long Comment", package_epub("Long Comment", 0)),
            ("Long Author", package_epub("Long Author", 0)),
        ],
    )
    .await;
    let long_title = "T".repeat(513);
    let long_author = "A".repeat(1025);
    let calibre_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!(
            "sqlite://{}",
            calibre_dir.path().join("metadata.db").display()
        ))
        .await
        .unwrap();
    for (statement, value) in [
        (
            "UPDATE books SET title = ? WHERE id = 2",
            long_title.clone(),
        ),
        (
            "INSERT INTO comments (book, text) VALUES (3, ?)",
            "c".repeat(65_537),
        ),
        (
            "INSERT INTO authors (id, name) VALUES (2, ?)",
            long_author.clone(),
        ),
    ] {
        sqlx::query(statement)
            .bind(value)
            .execute(&calibre_pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE books_authors_link SET author = 2 WHERE book = 4")
        .execute(&calibre_pool)
        .await
        .unwrap();
    calibre_pool.close().await;

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 1, "{report:?}");
    assert_eq!(report.books_skipped, 3, "{report:?}");
    for expected in [
        "Book ID 2: Book title is longer than 512 characters",
        "Book description is longer than 65536 characters",
        "Author byline is longer than 1024 characters",
    ] {
        assert!(
            report.errors.iter().any(|reason| reason.contains(expected)),
            "{expected}: {report:?}"
        );
    }
    assert!(report
        .errors
        .iter()
        .all(|reason| !reason.contains(&long_title) && !reason.contains(&long_author)));
    assert!(
        report
            .errors
            .iter()
            .all(|reason| !reason.contains("Validation error")),
        "{report:?}"
    );
    assert_eq!(
        files_under(&storage_dir.path().join("library")),
        vec!["Package Author/Within Limits/Within Limits.epub".to_string()]
    );
}

#[tokio::test]
async fn calibre_import_keeps_series_numbers_and_tags_and_drops_them_with_their_last_book() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let catalog = Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone()));
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    let long_tag = "x".repeat(MAX_TAG_CHARS + 1);
    let statements = [
        "INSERT INTO authors (id, name, sort) VALUES (1, 'Terry Pratchett', 'Pratchett, Terry')"
            .to_string(),
        "INSERT INTO series (id, name, sort) VALUES (1, 'The Discworld', 'Discworld, The')"
            .to_string(),
        "INSERT INTO tags (id, name) VALUES (1, 'Fantasy'), (2, 'Humour'), (3, 'fantasy')"
            .to_string(),
        format!("INSERT INTO tags (id, name) VALUES (4, '{long_tag}')"),
        "INSERT INTO books (id, title, path, series_index) VALUES (1, 'Mort', 'P/Mort (1)', 4.0), (2, 'Sourcery', 'P/Sourcery (2)', 1.5), (3, 'Nation', 'P/Nation (3)', 1.0), (4, 'Too Long', 'P/Too Long (4)', 1.0)"
            .to_string(),
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 1), (3, 1), (4, 1)"
            .to_string(),
        "INSERT INTO books_series_link (book, series) VALUES (1, 1), (2, 1)".to_string(),
        "INSERT INTO books_tags_link (book, tag) VALUES (1, 1), (1, 2), (2, 2), (3, 3), (4, 4)"
            .to_string(),
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Mort'), (2, 'EPUB', 1, 'Sourcery'), (3, 'EPUB', 1, 'Nation'), (4, 'EPUB', 1, 'Too Long')"
            .to_string(),
    ];
    for statement in statements {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&calibre_pool)
            .await
            .unwrap();
    }
    for (folder, title) in [
        ("P/Mort (1)", "Mort"),
        ("P/Sourcery (2)", "Sourcery"),
        ("P/Nation (3)", "Nation"),
        ("P/Too Long (4)", "Too Long"),
    ] {
        let book_dir = calibre_dir.path().join(folder);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(
            book_dir.join(format!("{title}.epub")),
            package_epub(title, 0),
        )
        .unwrap();
    }
    let importer = SqliteCalibreImporter::new(
        catalog.clone(),
        book_repo.clone(),
        Arc::new(SqliteBookFileRepository::new(app_pool.clone())),
        Arc::new(LocalFileStorage::new(storage_dir.path())),
    );

    let report = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(report.books_imported, 4, "{:?}", report.errors);
    assert!(
        report.warnings[0].contains("Book ID 4") && !report.warnings[0].contains(&long_tag),
        "{report:?}"
    );
    let in_series = book_repo
        .search_with_filter(
            &BookFilter {
                series: Some("the discworld".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::SeriesIndex,
        )
        .await
        .unwrap();
    let placed: Vec<(&str, f64)> = in_series
        .iter()
        .map(|book| {
            let entry = book.series.as_ref().unwrap();
            (book.title.as_str(), entry.index.value())
        })
        .collect();
    assert_eq!(placed, [("Sourcery", 1.5), ("Mort", 4.0)]);
    assert_eq!(
        in_series[0].series.as_ref().unwrap().series.sort_name,
        "Discworld, The"
    );
    let fantasy: Vec<String> = book_repo
        .search_with_filter(
            &BookFilter {
                tag: Some("FANTASY".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap()
        .into_iter()
        .map(|book| book.title)
        .collect();
    assert_eq!(fantasy, ["Mort", "Nation"]);
    let tag_names: Vec<String> = sqlx::query_scalar("SELECT name FROM tags ORDER BY name")
        .fetch_all(&app_pool)
        .await
        .unwrap();
    assert_eq!(tag_names, ["Fantasy", "Humour"]);
    let found_by_search = book_repo
        .search_with_filter(
            &BookFilter::text(Some("discworld")),
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap();
    assert_eq!(found_by_search.len(), 2);

    for book in &in_series {
        catalog.delete_book(book.id).await.unwrap();
    }
    let series_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM series")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_eq!(series_left, 0);
    let tag_names: Vec<String> = sqlx::query_scalar("SELECT name FROM tags ORDER BY name")
        .fetch_all(&app_pool)
        .await
        .unwrap();
    assert_eq!(tag_names, ["Fantasy"]);
}

#[tokio::test]
async fn calibre_import_keeps_publisher_date_languages_identifiers_and_sort_title() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let catalog = Arc::new(SqliteLibraryUnitOfWork::new(app_pool.clone()));
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    let statements = [
        "INSERT INTO authors (id, name, sort) VALUES (1, 'Terry Pratchett', 'Pratchett, Terry')",
        "INSERT INTO books (id, title, path, sort, pubdate, uuid) VALUES (1, 'La Huitième Couleur', 'P/Couleur (1)', 'Huitième Couleur, La', '1983-11-24 00:00:00+00:00', 'f1a2b3c4-0000-4000-8000-000000000001'), (2, 'Nation', 'P/Nation (2)', 'Nation', '0101-01-01 00:00:00+00:00', 'f1a2b3c4-0000-4000-8000-000000000002'), (3, 'Broken', 'P/Broken (3)', 'Broken', '0101-01-01 00:00:00+00:00', 'f1a2b3c4-0000-4000-8000-000000000003')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (2, 1), (3, 1)",
        "INSERT INTO publishers (id, name) VALUES (1, 'L''Atalante')",
        "INSERT INTO books_publishers_link (book, publisher) VALUES (1, 1)",
        "INSERT INTO languages (id, lang_code) VALUES (1, 'fra'), (2, 'eng')",
        "INSERT INTO books_languages_link (book, lang_code, item_order) VALUES (1, 2, 1), (1, 1, 0), (2, 2, 0)",
        "INSERT INTO identifiers (book, type, val) VALUES (1, 'isbn', '0-441-01359-7'), (1, 'goodreads', '34536'), (3, 'isbn', '0-441-01359-8')",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Couleur'), (2, 'EPUB', 1, 'Nation'), (3, 'EPUB', 1, 'Broken')",
    ];
    for statement in statements {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    for (folder, file) in [
        ("P/Couleur (1)", "Couleur"),
        ("P/Nation (2)", "Nation"),
        ("P/Broken (3)", "Broken"),
    ] {
        let book_dir = calibre_dir.path().join(folder);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(book_dir.join(format!("{file}.epub")), package_epub(file, 0)).unwrap();
    }
    let importer = SqliteCalibreImporter::new(
        catalog.clone(),
        book_repo.clone(),
        Arc::new(SqliteBookFileRepository::new(app_pool.clone())),
        Arc::new(LocalFileStorage::new(storage_dir.path())),
    );

    let report = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(report.books_imported, 3, "{:?}", report.errors);
    assert_eq!(report.books_skipped, 0);
    assert_eq!(report.warnings.len(), 1, "{report:?}");
    assert!(
        report.warnings[0].starts_with("Book ID 3 ('Broken') was imported without: Identifier"),
        "{report:?}"
    );
    let in_french = book_repo
        .search_with_filter(
            &BookFilter {
                language: Some(LanguageCode::parse("fr").unwrap()),
                ..BookFilter::default()
            },
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap();
    assert_eq!(in_french.len(), 1);
    let couleur = book_repo.get_by_id(in_french[0].id).await.unwrap().unwrap();
    assert_eq!(couleur.title_sort, "Huitième Couleur, La");
    let publication = &couleur.publication;
    assert_eq!(publication.publisher.as_deref(), Some("L'Atalante"));
    assert_eq!(
        publication.published.as_ref().map(|date| date.as_str()),
        Some("1983-11-24")
    );
    let codes: Vec<&str> = publication.languages.iter().map(|l| l.code()).collect();
    assert_eq!(codes, ["fra", "eng"]);
    let identifiers: Vec<(&str, &str)> = publication
        .identifiers
        .iter()
        .map(|identifier| (identifier.scheme.as_str(), identifier.value.as_str()))
        .collect();
    assert_eq!(
        identifiers,
        [
            ("calibre", "f1a2b3c4-0000-4000-8000-000000000001"),
            ("goodreads", "34536"),
            ("isbn", "9780441013593"),
        ]
    );
    let by_publisher = book_repo
        .search_with_filter(
            &BookFilter {
                publisher: Some("l'atalante".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap();
    assert_eq!(by_publisher.len(), 1);
    let nation = book_repo
        .search_with_filter(&BookFilter::text(Some("nation")), BookSortOrder::TitleAsc)
        .await
        .unwrap();
    assert_eq!(nation[0].publication.published, None);
    assert_eq!(nation[0].publication.publisher, None);

    catalog.delete_book(couleur.id).await.unwrap();
    let publishers_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM publishers")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_eq!(publishers_left, 0);
}

#[tokio::test]
async fn reimporting_repairs_an_old_import_matched_by_file_content() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let book_repo = Arc::new(SqliteBookRepository::new(app_pool.clone()));
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name, sort) VALUES (1, 'Terry Pratchett', 'Pratchett, Terry'), (2, 'Neil Gaiman', 'Gaiman, Neil')",
        "INSERT INTO books (id, title, path, uuid, timestamp) VALUES (1, 'Good Omens', 'P/Good Omens (1)', 'aaaaaaaa-0000-4000-8000-000000000001', '2014-03-02 18:04:05.123456+00:00')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1), (1, 2)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Good Omens')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    let book_dir = calibre_dir.path().join("P/Good Omens (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(
        book_dir.join("Good Omens.epub"),
        package_epub("Good Omens", 0),
    )
    .unwrap();
    let importer = importer_for(&app_pool, storage_dir.path());
    let first = importer.import_from_path(calibre_dir.path()).await.unwrap();
    assert_eq!(first.books_imported, 1, "{first:?}");
    let (book_id, added_at): (String, String) = sqlx::query_as("SELECT id, created_at FROM books")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_eq!(added_at, "2014-03-02T18:04:05.123456+00:00");
    for statement in [
        "INSERT INTO authors (id, name, sort_name) VALUES ('0b0b0b0b-0000-4000-8000-000000000000', 'Terry Pratchett, Neil Gaiman', 'Terry Pratchett, Neil Gaiman')",
        "DELETE FROM book_contributors",
        "INSERT INTO book_contributors (book_id, author_id, role, position) SELECT id, '0b0b0b0b-0000-4000-8000-000000000000', 'aut', 0 FROM books",
        "UPDATE books SET author_sort = 'Terry Pratchett, Neil Gaiman', created_at = '2026-12-01T00:00:00+00:00'",
        "DELETE FROM book_identifiers",
        "DELETE FROM authors WHERE name <> 'Terry Pratchett, Neil Gaiman'",
    ] {
        sqlx::query(statement).execute(&app_pool).await.unwrap();
    }
    sqlx::query("INSERT INTO tags (id, name) VALUES (1, 'Fantasy')")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO books_tags_link (book, tag) VALUES (1, 1)")
        .execute(&calibre_pool)
        .await
        .unwrap();

    let repaired = importer.import_from_path(calibre_dir.path()).await.unwrap();

    assert_eq!(
        (
            repaired.books_imported,
            repaired.books_updated,
            repaired.books_skipped
        ),
        (0, 1, 0),
        "{repaired:?}"
    );
    let book = book_repo
        .get_by_id(book_id.parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(book.byline(), "Terry Pratchett & Neil Gaiman");
    assert_eq!(book.tags[0].name, "Fantasy");
    assert_eq!(
        book.created_at.to_rfc3339(),
        "2014-03-02T18:04:05.123456+00:00"
    );
    let author_names: Vec<String> = sqlx::query_scalar("SELECT name FROM authors ORDER BY name")
        .fetch_all(&app_pool)
        .await
        .unwrap();
    assert_eq!(author_names, ["Neil Gaiman", "Terry Pratchett"]);
    let files: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM book_files")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_eq!(files, 1);

    sqlx::query("UPDATE books SET uuid = 'bbbbbbbb-0000-4000-8000-000000000002'")
        .execute(&calibre_pool)
        .await
        .unwrap();
    sqlx::query("UPDATE books SET title = 'Another Book'")
        .execute(&calibre_pool)
        .await
        .unwrap();
    let foreign = importer.import_from_path(calibre_dir.path()).await.unwrap();
    assert_eq!(foreign.books_updated, 0, "{foreign:?}");
    assert_eq!(foreign.books_skipped, 1);
    assert!(
        foreign.errors[0].contains("another Calibre book"),
        "{foreign:?}"
    );
    let title: String = sqlx::query_scalar("SELECT title FROM books")
        .fetch_one(&app_pool)
        .await
        .unwrap();
    assert_eq!(title, "Good Omens");
}

#[tokio::test]
async fn an_unreadable_calibre_added_date_is_left_out_with_a_warning() {
    let app_pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let storage_dir = tempdir().unwrap();
    let calibre_dir = tempdir().unwrap();
    let calibre_pool = setup_mock_calibre_db(&calibre_dir.path().join("metadata.db")).await;
    for statement in [
        "INSERT INTO authors (id, name) VALUES (1, 'Someone')",
        "INSERT INTO books (id, title, path, timestamp) VALUES (1, 'Dated', 'S/Dated (1)', 'yesterday')",
        "INSERT INTO books_authors_link (book, author) VALUES (1, 1)",
        "INSERT INTO data (book, format, uncompressed_size, name) VALUES (1, 'EPUB', 1, 'Dated')",
    ] {
        sqlx::query(statement).execute(&calibre_pool).await.unwrap();
    }
    let book_dir = calibre_dir.path().join("S/Dated (1)");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Dated.epub"), package_epub("Dated", 0)).unwrap();

    let report = importer_for(&app_pool, storage_dir.path())
        .import_from_path(calibre_dir.path())
        .await
        .unwrap();

    assert_eq!(report.books_imported, 1, "{report:?}");
    assert_eq!(
        report.warnings,
        ["Book ID 1 ('Dated') was imported without: Added date 'yesterday' cannot be read"]
    );
}
