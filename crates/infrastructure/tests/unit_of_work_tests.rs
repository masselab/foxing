use domain::{
    AuthorRepository, BookFormat, BookRegistration, BookRepository, ContentDigest, DomainError,
    FileStorage, LibraryUnitOfWork, NewBookFile,
};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookRepository, SqliteLibraryUnitOfWork,
};
use infrastructure::storage::LocalFileStorage;

fn digest(seed: char) -> ContentDigest {
    ContentDigest::from_hex(seed.to_string().repeat(64)).unwrap()
}

fn registration(title: &str, files: Vec<NewBookFile>) -> BookRegistration {
    BookRegistration {
        author_name: "Ursula K. Le Guin".to_string(),
        title: title.to_string(),
        description: None,
        cover_path: None,
        files,
    }
}

fn file(path: &str, seed: char) -> NewBookFile {
    NewBookFile {
        format: BookFormat::Epub,
        file_path: path.to_string(),
        size_bytes: 42,
        digest: digest(seed),
    }
}

#[tokio::test]
async fn register_book_commits_author_book_and_files_together() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let catalog = SqliteLibraryUnitOfWork::new(pool.clone());

    let registered = catalog
        .register_book(registration(
            "The Dispossessed",
            vec![file("library/a/b.epub", 'a')],
        ))
        .await
        .unwrap();

    assert_eq!(registered.files.len(), 1);
    assert_eq!(
        SqliteBookRepository::new(pool.clone())
            .list_summaries()
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn failed_file_insert_rolls_back_the_book_and_its_new_author() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let catalog = SqliteLibraryUnitOfWork::new(pool.clone());

    let outcome = catalog
        .register_book(registration(
            "The Lathe of Heaven",
            vec![
                file("library/same/path.epub", 'b'),
                file("library/same/path.epub", 'c'),
            ],
        ))
        .await;

    assert!(
        matches!(outcome, Err(DomainError::Conflict(_))),
        "{outcome:?}"
    );
    assert!(SqliteBookRepository::new(pool.clone())
        .list_summaries()
        .await
        .unwrap()
        .is_empty());
    assert!(SqliteAuthorRepository::new(pool)
        .list_all()
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn duplicate_content_is_a_conflict_and_leaves_no_partial_book() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let catalog = SqliteLibraryUnitOfWork::new(pool.clone());
    catalog
        .register_book(registration(
            "Earthsea",
            vec![file("library/e/1.epub", 'd')],
        ))
        .await
        .unwrap();

    let duplicate = catalog
        .register_book(registration(
            "Earthsea copy",
            vec![file("library/e/2.epub", 'd')],
        ))
        .await;

    assert!(matches!(duplicate, Err(DomainError::Conflict(_))));
    assert_eq!(
        SqliteBookRepository::new(pool)
            .list_summaries()
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn registration_without_files_is_rejected() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let outcome = SqliteLibraryUnitOfWork::new(pool)
        .register_book(registration("Empty", vec![]))
        .await;
    assert!(matches!(outcome, Err(DomainError::ValidationError(_))));
}

#[tokio::test]
async fn storage_moves_never_overwrite_and_directories_are_claimed_uniquely() {
    let dir = tempfile::tempdir().unwrap();
    let storage = LocalFileStorage::new(dir.path());
    storage.save_bytes("tmp/a.epub", b"first").await.unwrap();
    storage.save_bytes("tmp/b.epub", b"second").await.unwrap();

    let first_dir = storage
        .claim_unique_directory("library/Author/Title")
        .await
        .unwrap();
    let second_dir = storage
        .claim_unique_directory("library/Author/Title")
        .await
        .unwrap();
    assert_eq!(first_dir, "library/Author/Title");
    assert_eq!(second_dir, "library/Author/Title (2)");

    storage
        .move_file("tmp/a.epub", "library/Author/Title/book.epub")
        .await
        .unwrap();
    let clobber = storage
        .move_file("tmp/b.epub", "library/Author/Title/book.epub")
        .await;
    assert!(matches!(clobber, Err(DomainError::Conflict(_))));
    assert_eq!(
        std::fs::read(dir.path().join("library/Author/Title/book.epub")).unwrap(),
        b"first"
    );
    assert!(dir.path().join("tmp/b.epub").exists());

    let fingerprint = storage
        .fingerprint("library/Author/Title/book.epub")
        .await
        .unwrap();
    assert_eq!(fingerprint.size_bytes, 5);
    assert_eq!(
        fingerprint.digest.as_str(),
        "a7937b64b8caa58f03721bb6bacf5c78cb235febe0e70b1b84cd99541461a08e"
    );
}

fn numbered_registration(author: &str, title: &str, seed: usize) -> BookRegistration {
    BookRegistration {
        author_name: author.to_string(),
        title: title.to_string(),
        description: None,
        cover_path: None,
        files: vec![NewBookFile {
            format: BookFormat::Epub,
            file_path: format!("library/{author}/{title}.epub"),
            size_bytes: 10,
            digest: ContentDigest::from_hex(format!("{seed:064x}")).unwrap(),
        }],
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_registrations_on_a_file_database_all_commit() {
    let mut failures = Vec::new();
    for run in 0..30usize {
        let dir = tempfile::tempdir().unwrap();
        let pool = init_sqlite_pool(&format!(
            "sqlite://{}?mode=rwc",
            dir.path().join("app.db").display()
        ))
        .await
        .unwrap();
        let catalog = std::sync::Arc::new(SqliteLibraryUnitOfWork::new(pool.clone()));
        let tasks: Vec<_> = (0..2usize)
            .map(|lane| {
                let catalog = catalog.clone();
                let registration =
                    numbered_registration(&format!("Author {run}-{lane}"), "Title", run * 2 + lane + 1);
                tokio::spawn(async move { catalog.register_book(registration).await })
            })
            .collect();
        for task in tasks {
            if let Err(error) = task.await.unwrap() {
                failures.push(format!("run {run}: {error}"));
            }
        }
        pool.close().await;
    }
    assert!(failures.is_empty(), "{} failures: {failures:?}", failures.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn registration_survives_unrelated_writes_committing_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("app.db").display()
    ))
    .await
    .unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let background_writer = {
        let pool = pool.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            let mut writes = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                sqlx::query(
                    "INSERT INTO plugin_configs (plugin_id, enabled, config_json, updated_at) VALUES ('p', 1, '{}', ?) ON CONFLICT(plugin_id) DO UPDATE SET updated_at = excluded.updated_at",
                )
                .bind(writes.to_string())
                .execute(&pool)
                .await
                .unwrap();
                writes += 1;
            }
        })
    };
    let catalog = SqliteLibraryUnitOfWork::new(pool.clone());
    let mut failures = Vec::new();
    for index in 0..100usize {
        if let Err(error) = catalog
            .register_book(numbered_registration(&format!("Solo {index}"), "Book", 10_000 + index))
            .await
        {
            failures.push(error.to_string());
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    background_writer.await.unwrap();
    assert!(failures.is_empty(), "{} failures: {failures:?}", failures.len());
}

async fn author_names(pool: &sqlx::SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM authors ORDER BY name")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn deleting_the_last_book_of_an_author_removes_that_author() {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!("sqlite://{}?mode=rwc", dir.path().join("catalog.db").display()))
        .await
        .unwrap();
    let catalog = SqliteLibraryUnitOfWork::new(pool.clone());
    let books = SqliteBookRepository::new(pool.clone());
    let first = catalog
        .register_book(registration("The Dispossessed", vec![file("library/a/1.epub", 'a')]))
        .await
        .unwrap();
    let second = catalog
        .register_book(registration("The Left Hand of Darkness", vec![file("library/a/2.epub", 'b')]))
        .await
        .unwrap();

    books.delete(first.book.id).await.unwrap();
    assert_eq!(author_names(&pool).await, vec!["Ursula K. Le Guin".to_string()]);

    books.delete(second.book.id).await.unwrap();
    assert!(author_names(&pool).await.is_empty());
}
