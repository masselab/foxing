use crate::support::TestApp;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{Book, BookFile, BookFormat};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn test_api_books_list_and_download_flow() {
    let test_app = TestApp::new().await;
    let author_repo = test_app.author_repo.clone();
    let app = test_app.router.clone();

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
    let book = Book::new(
        "Fondation",
        vec![domain::Contributor::author(author.clone())],
        Some("Cycle de SF".into()),
        None,
    )
    .unwrap();
    test_app.state.book_repo.insert(&book).await.unwrap();

    let book_content = b"Binary stream for Fondation EPUB";
    let file_rel_path = "library/Isaac_Asimov/Fondation/Fondation.epub";
    test_app
        .state
        .file_storage
        .save_bytes(file_rel_path, book_content)
        .await
        .unwrap();

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        file_rel_path,
        book_content.len() as u64,
    )
    .unwrap();
    crate::support::store_book_file(&test_app, &book_file).await;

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

#[tokio::test]
async fn test_api_books_filtering_and_sorting() {
    let test_app = TestApp::new().await;
    let author_repo = test_app.author_repo.clone();
    let app = test_app.router.clone();

    let author_a = author_repo.get_or_create("Camus").await.unwrap();
    let author_b = author_repo.get_or_create("Zola").await.unwrap();

    let book1 = Book::new(
        "La Peste",
        vec![domain::Contributor::author(author_a.clone())],
        None,
        None,
    )
    .unwrap();
    let book2 = Book::new(
        "Germinal",
        vec![domain::Contributor::author(author_b.clone())],
        None,
        None,
    )
    .unwrap();
    test_app.state.book_repo.insert(&book1).await.unwrap();
    test_app.state.book_repo.insert(&book2).await.unwrap();

    let file1 = BookFile::new(book1.id, BookFormat::Epub, "path1.epub", 500).unwrap();
    let file2 = BookFile::new(book2.id, BookFormat::Pdf, "path2.pdf", 600).unwrap();
    crate::support::store_book_file(&test_app, &file1).await;
    crate::support::store_book_file(&test_app, &file2).await;

    let res_epub = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books?format=epub")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_epub.status(), StatusCode::OK);
    let bytes = res_epub.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(json_str.contains("La Peste"));
    assert!(!json_str.contains("Germinal"));

    let res_sort = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/books?sort=title_asc")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_sort.status(), StatusCode::OK);
    let bytes = res_sort.into_body().collect().await.unwrap().to_bytes();
    let json_str = String::from_utf8(bytes.to_vec()).unwrap();
    let germinal_pos = json_str.find("Germinal").unwrap();
    let peste_pos = json_str.find("La Peste").unwrap();
    assert!(germinal_pos < peste_pos);
}
