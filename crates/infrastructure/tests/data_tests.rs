use bytes::Bytes;
use domain::{
    Author, AuthorRepository, Book, BookFile, BookFileRepository, BookFilter, BookFormat,
    BookRepository, BookSortOrder, Contributor, Device, DeviceKind, DeviceRepository, FileStorage,
    SmtpConfig, SmtpConfigRepository, SmtpEncryption,
};
use futures_util::stream;
use futures_util::StreamExt;
use infrastructure::crypto::{AppSecret, SecretCipher};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteDeviceRepository, SqliteSmtpConfigRepository,
};
use infrastructure::storage::LocalFileStorage;
use sqlx::Row;
use tempfile::tempdir;

async fn store_book_file(pool: &sqlx::SqlitePool, file: &BookFile) {
    sqlx::query("INSERT INTO book_files (id, book_id, format, file_path, size_bytes) VALUES (?, ?, ?, ?, ?)")
        .bind(file.id.to_string())
        .bind(file.book_id.to_string())
        .bind(file.format.extension())
        .bind(&file.file_path)
        .bind(i64::try_from(file.size_bytes).unwrap())
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn test_sqlite_repositories_full_flow() {
    let pool = init_sqlite_pool("sqlite::memory:")
        .await
        .expect("Failed to init in-memory sqlite");

    let author_repo = SqliteAuthorRepository::new(pool.clone());
    let book_repo = SqliteBookRepository::new(pool.clone());
    let file_repo = SqliteBookFileRepository::new(pool.clone());

    let author1 = author_repo
        .get_or_create("Victor Hugo")
        .await
        .expect("Create author");
    let author2 = author_repo
        .get_or_create("Victor Hugo")
        .await
        .expect("Get existing author");
    assert_eq!(author1.id, author2.id);
    assert_eq!(author1.name, "Victor Hugo");

    let book = Book::new(
        "Les Misérables",
        vec![Contributor::author(author1.clone())],
        Some("Un chef d'oeuvre".into()),
        None,
    )
    .expect("Valid book creation");
    book_repo.insert(&book).await.expect("Insert book");

    let fetched = book_repo.get_by_id(book.id).await.expect("Get book");
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().title, "Les Misérables");

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "Victor Hugo/Les Miserables/book.epub",
        1024,
    )
    .expect("Valid book file creation");
    store_book_file(&pool, &book_file).await;

    let files = file_repo
        .get_by_book_id(book.id)
        .await
        .expect("Get files by book id");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].format, BookFormat::Epub);

    let summaries = book_repo.list_summaries().await.expect("List summaries");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].title, "Les Misérables");
    assert_eq!(summaries[0].byline(), "Victor Hugo");
    assert_eq!(summaries[0].formats, vec![BookFormat::Epub]);

    let search_res = book_repo.search("Hugo").await.expect("Search by author");
    assert_eq!(search_res.len(), 1);

    let search_title = book_repo
        .search("Misérables")
        .await
        .expect("Search by title");
    assert_eq!(search_title.len(), 1);

    let search_none = book_repo.search("Zola").await.expect("Search no match");
    assert_eq!(search_none.len(), 0);

    let mut updated_book = book.clone();
    let author_zola = author_repo
        .get_or_create("Émile Zola")
        .await
        .expect("Create Zola");
    updated_book
        .update_metadata("Germinal", Some("Roman naturaliste".to_string()))
        .expect("Update valid");
    updated_book
        .replace_contributors(vec![Contributor::author(author_zola.clone())])
        .expect("Replace author");
    book_repo
        .update(&updated_book)
        .await
        .expect("Persist update");

    let reloaded = book_repo
        .get_by_id(book.id)
        .await
        .expect("Get book")
        .expect("Book exists");
    assert_eq!(reloaded.title, "Germinal");
    assert_eq!(reloaded.contributors[0].author.id, author_zola.id);
    assert_eq!(reloaded.description, Some("Roman naturaliste".to_string()));
}

#[tokio::test]
async fn test_local_file_storage_streaming_and_security() {
    let dir = tempdir().expect("Create temp dir");
    let storage = LocalFileStorage::new(dir.path());

    let sanitized = storage
        .sanitize_path_component("Victor / Hugo: The Master?*")
        .expect("Sanitize");
    assert_eq!(sanitized, "Victor _ Hugo_ The Master");

    let invalid_sanitization = storage.sanitize_path_component("...////****");
    assert!(invalid_sanitization.is_err());

    let traversal = storage.get_file_stream("../../../etc/passwd").await;
    assert!(traversal.is_err());

    let content = b"Sample EPUB binary data stream";
    let byte_stream =
        stream::once(async move { Ok::<_, std::io::Error>(Bytes::from_static(content)) }).boxed();

    let bytes_saved = storage
        .save_file("authors/test/book.epub", byte_stream)
        .await
        .expect("Save stream");
    assert_eq!(bytes_saved, content.len() as u64);

    let mut read_stream = storage
        .get_file_stream("authors/test/book.epub")
        .await
        .expect("Get stream");

    let mut read_bytes = Vec::new();
    while let Some(chunk) = read_stream.next().await {
        let chunk = chunk.expect("Read chunk");
        read_bytes.extend_from_slice(&chunk);
    }
    assert_eq!(read_bytes, content);
}

#[tokio::test]
async fn test_sqlite_foreign_keys_and_connection_options() {
    let dir = tempdir().expect("Create temp dir");
    let db_path = dir.path().join("test.db");
    let db_url = format!("sqlite://{}", db_path.to_str().expect("Path to str"));
    let pool = init_sqlite_pool(&db_url).await.expect("Init sqlite pool");

    let row = sqlx::query("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .expect("Query foreign keys");
    let fk_enabled: i64 = row.try_get(0).unwrap();
    assert_eq!(fk_enabled, 1);

    let row = sqlx::query("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .expect("Query journal mode");
    let journal_mode: String = row.try_get(0).unwrap();
    assert_eq!(journal_mode.to_lowercase(), "wal");

    let row = sqlx::query("PRAGMA busy_timeout")
        .fetch_one(&pool)
        .await
        .expect("Query busy timeout");
    let busy_timeout: i64 = row.try_get(0).unwrap();
    assert_eq!(busy_timeout, 5000);

    let book_repo = SqliteBookRepository::new(pool.clone());
    let unsaved_author = Contributor::author(Author::new("Ghost Writer").unwrap());
    let orphan_book = Book::new("Orphan", vec![unsaved_author], None, None).expect("Valid book");
    let insert_result = book_repo.insert(&orphan_book).await;
    assert!(insert_result.is_err());
}

#[tokio::test]
async fn test_sqlite_search_with_filter() {
    let pool = init_sqlite_pool("sqlite::memory:")
        .await
        .expect("Failed to init in-memory sqlite");
    let author_repo = SqliteAuthorRepository::new(pool.clone());
    let book_repo = SqliteBookRepository::new(pool.clone());

    let author_a = author_repo.get_or_create("Albert Camus").await.unwrap();
    let author_z = author_repo.get_or_create("Stefan Zweig").await.unwrap();

    let book1 = Book::new(
        "La Peste",
        vec![Contributor::author(author_a.clone())],
        Some("Un roman".into()),
        None,
    )
    .unwrap();
    let book2 = Book::new(
        "L'Étranger",
        vec![Contributor::author(author_a.clone())],
        Some("Absurde".into()),
        None,
    )
    .unwrap();
    let book3 = Book::new(
        "Le Joueur d'échecs",
        vec![Contributor::author(author_z.clone())],
        Some("Échecs".into()),
        None,
    )
    .unwrap();

    book_repo.insert(&book1).await.unwrap();
    book_repo.insert(&book2).await.unwrap();
    book_repo.insert(&book3).await.unwrap();

    let file1 = BookFile::new(book1.id, BookFormat::Epub, "a/peste.epub", 100).unwrap();
    let file2 = BookFile::new(book2.id, BookFormat::Pdf, "a/etranger.pdf", 200).unwrap();
    let file3 = BookFile::new(book3.id, BookFormat::Epub, "z/echecs.epub", 300).unwrap();

    store_book_file(&pool, &file1).await;
    store_book_file(&pool, &file2).await;
    store_book_file(&pool, &file3).await;

    let epubs = book_repo
        .search_with_filter(
            &BookFilter {
                format: Some(BookFormat::Epub),
                ..BookFilter::default()
            },
            BookSortOrder::Recent,
        )
        .await
        .unwrap();
    assert_eq!(epubs.len(), 2);

    let pdfs = book_repo
        .search_with_filter(
            &BookFilter {
                format: Some(BookFormat::Pdf),
                ..BookFilter::default()
            },
            BookSortOrder::Recent,
        )
        .await
        .unwrap();
    assert_eq!(pdfs.len(), 1);
    assert_eq!(pdfs[0].title, "L'Étranger");

    let sorted_title = book_repo
        .search_with_filter(&BookFilter::default(), BookSortOrder::TitleAsc)
        .await
        .unwrap();
    assert_eq!(sorted_title[0].title, "L'Étranger");

    let sorted_author = book_repo
        .search_with_filter(&BookFilter::default(), BookSortOrder::AuthorAsc)
        .await
        .unwrap();
    assert_eq!(sorted_author[0].byline(), "Albert Camus");

    let search_and_filter = book_repo
        .search_with_filter(
            &BookFilter {
                text: Some("Camus".to_string()),
                format: Some(BookFormat::Pdf),
                ..BookFilter::default()
            },
            BookSortOrder::Recent,
        )
        .await
        .unwrap();
    assert_eq!(search_and_filter.len(), 1);
    assert_eq!(search_and_filter[0].title, "L'Étranger");
}

#[tokio::test]
async fn test_sqlite_device_repository_crud() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let repo = SqliteDeviceRepository::new(pool);

    let initial = repo.list_all().await.unwrap();
    assert!(initial.is_empty());

    let device1 = Device::new(
        "Kindle Paperwhite",
        "camille@kindle.com",
        DeviceKind::Kindle,
    )
    .unwrap();
    let device2 = Device::new("Kobo Clara", "marie@kobo.com", DeviceKind::Kobo).unwrap();

    repo.insert(&device1).await.unwrap();
    repo.insert(&device2).await.unwrap();

    let listed = repo.list_all().await.unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].name, "Kindle Paperwhite");
    assert_eq!(listed[0].kind, DeviceKind::Kindle);
    assert_eq!(listed[1].name, "Kobo Clara");
    assert_eq!(listed[1].kind, DeviceKind::Kobo);

    let fetched = repo.get_by_id(device1.id).await.unwrap();
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().email.as_str(), "camille@kindle.com");

    let deleted = repo.delete(device1.id).await.unwrap();
    assert!(deleted);

    let fetched_after = repo.get_by_id(device1.id).await.unwrap();
    assert!(fetched_after.is_none());

    let listed_after = repo.list_all().await.unwrap();
    assert_eq!(listed_after.len(), 1);
    assert_eq!(listed_after[0].id, device2.id);

    let deleted_again = repo.delete(device1.id).await.unwrap();
    assert!(!deleted_again);
}

#[tokio::test]
async fn test_sqlite_smtp_config_repository() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let repo = SqliteSmtpConfigRepository::new(pool.clone(), test_cipher());

    let initial = repo.get_config().await.unwrap();
    assert!(initial.is_none());

    let config = SmtpConfig::new(
        "smtp.gmail.com",
        587,
        "user@gmail.com",
        "secretpassword16",
        SmtpEncryption::StartTls,
        "user@gmail.com",
        Some("Foxing".to_string()),
    )
    .unwrap();

    repo.save_config(&config).await.unwrap();

    let fetched = repo.get_config().await.unwrap();
    assert!(fetched.is_some());
    let fetched = fetched.unwrap();
    assert_eq!(fetched.host, "smtp.gmail.com");
    assert_eq!(fetched.port, 587);
    assert_eq!(fetched.username, "user@gmail.com");
    assert_eq!(fetched.password, "secretpassword16");
    let stored_password: String = sqlx::query_scalar("SELECT password FROM smtp_configs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(stored_password.starts_with("enc:v1:"));
    assert!(!stored_password.contains("secretpassword16"));
    assert_eq!(fetched.encryption, SmtpEncryption::StartTls);
    assert_eq!(fetched.sender_email.as_str(), "user@gmail.com");
    assert_eq!(fetched.sender_name, Some("Foxing".to_string()));

    let updated = SmtpConfig::new(
        "smtp.mail.com",
        465,
        "newuser@mail.com",
        "newsecretpass",
        SmtpEncryption::Tls,
        "newuser@mail.com",
        None,
    )
    .unwrap();

    repo.save_config(&updated).await.unwrap();

    let fetched_updated = repo.get_config().await.unwrap().unwrap();
    assert_eq!(fetched_updated.host, "smtp.mail.com");
    assert_eq!(fetched_updated.port, 465);
    assert_eq!(fetched_updated.username, "newuser@mail.com");
    assert_eq!(fetched_updated.encryption, SmtpEncryption::Tls);
    assert_eq!(fetched_updated.sender_name, None);
}

fn test_cipher() -> SecretCipher {
    let secret = AppSecret::from_passphrase("test-app-secret-with-at-least-32-chars").unwrap();
    SecretCipher::new(&secret, "smtp-password")
}

#[tokio::test]
async fn test_legacy_plaintext_smtp_password_is_encrypted_in_place() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    sqlx::query(
        "INSERT INTO smtp_configs (id, host, port, username, password, encryption, sender_email, sender_name, updated_at) \
         VALUES ('00000000-0000-0000-0000-000000000001', 'smtp.example.com', 587, 'u@example.com', 'legacy-plain', 'starttls', 'u@example.com', NULL, '2026-01-01T00:00:00+00:00')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = SqliteSmtpConfigRepository::new(pool.clone(), test_cipher());

    assert_eq!(
        repo.get_config().await.unwrap().unwrap().password,
        "legacy-plain"
    );
    assert_eq!(repo.encrypt_legacy_plaintext_passwords().await.unwrap(), 1);
    assert_eq!(repo.encrypt_legacy_plaintext_passwords().await.unwrap(), 0);

    let stored_password: String = sqlx::query_scalar("SELECT password FROM smtp_configs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(stored_password.starts_with("enc:v1:"));
    assert_eq!(
        repo.get_config().await.unwrap().unwrap().password,
        "legacy-plain"
    );
}

#[test]
fn test_secret_cipher_rejects_tampering_and_foreign_keys() {
    let cipher = test_cipher();
    let sealed = cipher.encrypt("hunter2").unwrap();
    assert_eq!(cipher.decrypt(&sealed).unwrap(), "hunter2");

    let other_secret =
        AppSecret::from_passphrase("another-secret-that-is-long-enough-too").unwrap();
    assert!(SecretCipher::new(&other_secret, "smtp-password")
        .decrypt(&sealed)
        .is_err());

    let mut tampered = sealed.clone();
    tampered.pop();
    tampered.push(if sealed.ends_with('A') { 'B' } else { 'A' });
    assert!(cipher.decrypt(&tampered).is_err());
    assert!(AppSecret::from_passphrase("too-short").is_err());
}

#[test]
fn test_app_secret_file_is_private_and_reused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let secret_path = dir.path().join("nested").join(".app_secret");

    let created = AppSecret::load_or_create(&secret_path).unwrap();
    let reloaded = AppSecret::load_or_create(&secret_path).unwrap();
    let sealed = SecretCipher::new(&created, "smtp-password")
        .encrypt("value")
        .unwrap();

    assert_eq!(
        SecretCipher::new(&reloaded, "smtp-password")
            .decrypt(&sealed)
            .unwrap(),
        "value"
    );
    let mode = std::fs::metadata(&secret_path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);

    std::fs::write(&secret_path, "short").unwrap();
    let error = AppSecret::load_or_create(&secret_path)
        .unwrap_err()
        .to_string();
    assert!(error.contains("Secret file"), "{error}");
}

#[tokio::test]
async fn test_search_page_paginates_counts_and_escapes_wildcards() {
    use domain::PageRequest;
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let authors = SqliteAuthorRepository::new(pool.clone());
    let books = SqliteBookRepository::new(pool.clone());
    let author = authors.get_or_create("Pagination Author").await.unwrap();
    for title in ["100% Pure", "Alpha", "Beta", "Gamma", "Under_score"] {
        books
            .insert(
                &Book::new(title, vec![Contributor::author(author.clone())], None, None).unwrap(),
            )
            .await
            .unwrap();
    }

    let first = books
        .search_page(
            &BookFilter::default(),
            BookSortOrder::TitleAsc,
            PageRequest::new(1, 2).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(first.total, 5);
    assert_eq!(first.page_count(), 3);
    assert_eq!(
        first
            .items
            .iter()
            .map(|b| b.title.as_str())
            .collect::<Vec<_>>(),
        ["100% Pure", "Alpha"]
    );

    let last = books
        .search_page(
            &BookFilter::default(),
            BookSortOrder::TitleAsc,
            PageRequest::new(3, 2).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(last.items.len(), 1);

    let percent = books
        .search_with_filter(
            &BookFilter {
                text: Some("%".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap();
    assert_eq!(
        percent.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(),
        ["100% Pure"]
    );
    let underscore = books
        .search_with_filter(
            &BookFilter {
                text: Some("_".to_string()),
                ..BookFilter::default()
            },
            BookSortOrder::TitleAsc,
        )
        .await
        .unwrap();
    assert_eq!(
        underscore
            .iter()
            .map(|b| b.title.as_str())
            .collect::<Vec<_>>(),
        ["Under_score"]
    );

    assert!(PageRequest::new(0, 10).is_err());
    assert!(PageRequest::new(1, PageRequest::MAX_PER_PAGE + 1).is_err());
}

#[tokio::test]
async fn stored_text_above_the_length_limits_is_listed_by_id_and_left_unchanged() {
    let dir = tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("library.db").display()
    ))
    .await
    .unwrap();
    let rows = [
        (
            "a-ok",
            "Short Author".to_string(),
            "b-ok",
            "\u{e9}".repeat(512),
            Some("d".repeat(65_536)),
        ),
        (
            "a-long",
            "A".repeat(1025),
            "b-long-title",
            "T".repeat(513),
            None,
        ),
        (
            "a-ok2",
            "Other Author".to_string(),
            "b-long-desc",
            "Fine".to_string(),
            Some("d".repeat(65_537)),
        ),
    ];
    for (author_id, author_name, book_id, title, description) in &rows {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?, ?)")
            .bind(author_id)
            .bind(author_name)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO books (id, title, author_sort, description, created_at) VALUES (?, ?, ?, ?, '2026-01-01T00:00:00Z')")
            .bind(book_id)
            .bind(title)
            .bind(author_name)
            .bind(description)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO book_contributors (book_id, author_id, role, position) VALUES (?, ?, 'aut', 0)")
            .bind(book_id)
            .bind(author_id)
            .execute(&pool)
            .await
            .unwrap();
    }

    let above_limits = infrastructure::sqlite::stored_text_above_limits(&pool)
        .await
        .unwrap();

    let listed: Vec<(&str, &str, usize, Vec<String>)> = above_limits
        .iter()
        .map(|above| (above.field, above.table, above.max_chars, above.ids.clone()))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("book title", "books", 512, vec!["b-long-title".to_string()]),
            (
                "book description",
                "books",
                65_536,
                vec!["b-long-desc".to_string()]
            ),
            ("author byline", "authors", 1024, vec!["a-long".to_string()]),
        ]
    );
    let title_chars: i64 =
        sqlx::query_scalar("SELECT length(title) FROM books WHERE id = 'b-long-title'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(title_chars, 513);
}
