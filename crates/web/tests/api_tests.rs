use application::{
    DownloadBookUseCase, GetBookCoverUseCase, SearchBooksUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository, FileStorage};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
};
use infrastructure::storage::LocalFileStorage;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::routes::app_router;
use web::state::AppState;

#[tokio::test]
async fn test_api_books_list_and_download_flow() {
    let dir = tempdir().expect("Create temp dir");
    let pool = init_sqlite_pool("sqlite::memory:").await.expect("Init sqlite");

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

    let state = AppState {
        upload_use_case,
        download_use_case,
        search_books_use_case,
        get_book_cover_use_case,
        list_plugins_use_case,
        get_plugin_config_use_case,
        save_plugin_config_use_case,
        file_storage: file_storage.clone(),
        book_repo: book_repo.clone(),
    };

    let app = app_router(state);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body_bytes[..], b"[]");

    let author = author_repo.get_or_create("Isaac Asimov").await.unwrap();
    let book = Book::new("Fondation", author.id, Some("Cycle de SF".into()), None).unwrap();
    book_repo.insert(&book).await.unwrap();

    let book_content = b"Binary stream for Fondation EPUB";
    let file_rel_path = "library/Isaac_Asimov/Fondation/Fondation.epub";
    file_storage.save_bytes(file_rel_path, book_content).await.unwrap();

    let book_file = BookFile::new(book.id, BookFormat::Epub, file_rel_path, book_content.len() as u64).unwrap();
    file_repo.insert(&book_file).await.unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(json_str.contains("Fondation"));
    assert!(json_str.contains("Isaac Asimov"));

    let download_uri = format!("/api/books/{}/download", book_file.id);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&download_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("content-type").unwrap(),
        "application/epub+zip"
    );

    let mut stream = response.into_body().into_data_stream();
    let mut downloaded_bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.unwrap();
        downloaded_bytes.extend_from_slice(&chunk);
    }
    assert_eq!(downloaded_bytes, book_content);
}
