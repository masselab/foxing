mod support;

use axum::http::StatusCode;
use domain::{BookFormat, DomainError};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;
use support::{minimal_epub, TestApp};
use web::auto_import::{AutoImport, DroppedFileOutcome, FAILED_DIR};

const CHAPTER: &str = "<html><body><p>x</p></body></html>";

async fn titles(app: &TestApp) -> Vec<String> {
    let (status, body) = app.get_text("/api/books").await;
    assert_eq!(status, StatusCode::OK);
    let books: Value = serde_json::from_str(&body).unwrap();
    books
        .as_array()
        .unwrap()
        .iter()
        .map(|book| book["title"].as_str().unwrap().to_string())
        .collect()
}

fn auto_import(app: &TestApp, dir: &Path) -> AutoImport {
    AutoImport::new(dir.to_path_buf(), app.state.upload_use_case.clone())
}

fn reason_of(failed_file: &Path) -> String {
    let mut reason_file = failed_file.as_os_str().to_owned();
    reason_file.push(".error.txt");
    std::fs::read_to_string(reason_file).expect("the reason sits next to the failed file")
}

#[tokio::test]
async fn an_imported_file_joins_the_library_and_leaves_the_folder() {
    let app = TestApp::new().await;
    let dropped = tempfile::tempdir().unwrap();
    let path = dropped.path().join("dune.epub");
    std::fs::write(&path, minimal_epub("Dune", "Frank Herbert", CHAPTER)).unwrap();

    let outcome = auto_import(&app, dropped.path())
        .import_file(&path, BookFormat::Epub)
        .await;

    assert!(
        matches!(outcome, DroppedFileOutcome::Imported(ref imported) if imported.book.title == "Dune")
    );
    assert!(!path.exists());
    assert_eq!(titles(&app).await, vec!["Dune".to_string()]);
}

#[tokio::test]
async fn a_file_already_in_the_library_is_set_aside_with_its_reason() {
    let app = TestApp::new().await;
    let dropped = tempfile::tempdir().unwrap();
    let epub = minimal_epub("Dune", "Frank Herbert", CHAPTER);
    let importer = auto_import(&app, dropped.path());
    let first = dropped.path().join("dune.epub");
    std::fs::write(&first, &epub).unwrap();
    importer.import_file(&first, BookFormat::Epub).await;
    std::fs::write(&first, &epub).unwrap();

    let outcome = importer.import_file(&first, BookFormat::Epub).await;

    let DroppedFileOutcome::Failed { reason, kept_at } = outcome else {
        panic!("a duplicate must not be imported twice");
    };
    assert!(matches!(reason, DomainError::Conflict(_)));
    let kept_at = kept_at.expect("the duplicate is kept");
    assert_eq!(kept_at, dropped.path().join(FAILED_DIR).join("dune.epub"));
    assert!(!first.exists());
    assert!(reason_of(&kept_at).contains("already in the library"));
    assert_eq!(titles(&app).await.len(), 1);
}

#[tokio::test]
async fn an_unreadable_book_is_set_aside_without_overwriting_an_earlier_failure() {
    let app = TestApp::new().await;
    let dropped = tempfile::tempdir().unwrap();
    let importer = auto_import(&app, dropped.path());
    let path = dropped.path().join("broken.epub");
    let mut kept = Vec::new();
    for _ in 0..2 {
        std::fs::write(&path, b"not a zip archive").unwrap();
        let DroppedFileOutcome::Failed { kept_at, .. } =
            importer.import_file(&path, BookFormat::Epub).await
        else {
            panic!("a broken EPUB must not be imported");
        };
        kept.push(kept_at.expect("the broken file is kept"));
    }

    let failed = dropped.path().join(FAILED_DIR);
    assert_eq!(
        kept,
        vec![failed.join("broken.epub"), failed.join("broken (2).epub")]
    );
    assert!(kept.iter().all(|file| file.exists()));
    assert!(titles(&app).await.is_empty());
}

#[tokio::test]
async fn the_watcher_imports_books_already_there_and_dropped_later() {
    let app = TestApp::new().await;
    let dropped = tempfile::tempdir().unwrap();
    std::fs::write(
        dropped.path().join("before.epub"),
        minimal_epub("Before", "Author", CHAPTER),
    )
    .unwrap();
    std::fs::write(dropped.path().join("notes.txt"), b"not a book").unwrap();
    std::fs::write(
        dropped.path().join(".hidden.epub"),
        minimal_epub("Hidden", "Author", CHAPTER),
    )
    .unwrap();

    let watcher = auto_import(&app, dropped.path())
        .with_timings(Duration::from_millis(100), Duration::from_millis(300))
        .spawn();
    tokio::time::sleep(Duration::from_millis(200)).await;
    std::fs::write(dropped.path().join("later.pdf.part"), b"partial download").unwrap();
    std::fs::write(
        dropped.path().join("after.epub"),
        minimal_epub("After", "Author", CHAPTER),
    )
    .unwrap();

    let mut imported = Vec::new();
    for _ in 0..100 {
        imported = titles(&app).await;
        imported.sort();
        if imported.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    watcher.abort();

    assert_eq!(imported, vec!["After".to_string(), "Before".to_string()]);
    let mut left: Vec<String> = std::fs::read_dir(dropped.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, vec![".hidden.epub", "later.pdf.part", "notes.txt"]);
}
