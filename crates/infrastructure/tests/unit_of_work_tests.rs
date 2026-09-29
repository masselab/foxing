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
