mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::{Book, BookFile, BookFormat};
use http_body_util::BodyExt;
use std::fs::File;
use std::io::Write;
use support::TestApp;
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn build_test_epub(file_path: &std::path::Path) {
    let file = File::create(file_path).unwrap();
    let mut zip = ZipWriter::new(file);

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\"?>\n\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
            <rootfiles>\n\
                <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n\
            </rootfiles>\n\
        </container>",
    )
    .unwrap();

    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <package xmlns=\"http://www.idpf.org/2007/opf\" unique-identifier=\"BookId\" version=\"2.0\">\n\
            <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
                <dc:title>Roman d'Aventure</dc:title>\n\
                <dc:creator>Jules Verne</dc:creator>\n\
                <dc:language>fr</dc:language>\n\
            </metadata>\n\
            <manifest>\n\
                <item id=\"c1\" href=\"c1.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
            </manifest>\n\
            <spine>\n\
                <itemref idref=\"c1\"/>\n\
            </spine>\n\
        </package>",
    )
    .unwrap();

    zip.start_file("OEBPS/c1.xhtml", stored).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <html xmlns=\"http://www.w3.org/1999/xhtml\">\n\
        <head><title>Chapitre Premier</title></head>\n\
        <body><h1>Le Depart</h1><p>En l'annee 1872, la maison portant le numero 7 de Saville-row...</p></body>\n\
        </html>",
    )
    .unwrap();

    zip.finish().unwrap();
}

async fn setup_app() -> (TestApp, BookFile, uuid::Uuid) {
    let app = TestApp::new().await;

    let author = app.author_repo.get_or_create("Jules Verne").await.unwrap();
    let book = Book::new(
        "Roman d'Aventure",
        vec![domain::Contributor::author(author.clone())],
        None,
        None,
    )
    .unwrap();
    app.state.book_repo.insert(&book).await.unwrap();

    let storage_rel_path = "books/verne.epub";
    let full_path = app.dir.path().join(storage_rel_path);
    std::fs::create_dir_all(full_path.parent().unwrap()).unwrap();
    build_test_epub(&full_path);
    let size = std::fs::metadata(&full_path).unwrap().len();

    let book_file = BookFile::new(book.id, BookFormat::Epub, storage_rel_path, size).unwrap();
    support::store_book_file(&app, &book_file).await;

    (app, book_file, book.id)
}

#[tokio::test]
async fn test_reader_page_and_stream_and_chapter() {
    let (test_app, book_file, _book_id) = setup_app().await;
    let app = test_app.router.clone();

    let reader_req = Request::builder()
        .uri(format!("/reader/{}", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(reader_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(html.contains("Foxing Reader"));
    assert!(html.contains("reader-header"));
    assert!(html.contains("Aventure"));
    assert!(html.contains("Jules Verne"));
    assert!(html.contains("reader-bottom-bar"));
    assert!(html.contains("prev-bottom-btn"));
    assert!(html.contains("next-bottom-btn"));
    assert!(html.contains("<leptos-island data-component=\"EpubReader_"));
    assert!(html.contains(&format!("&quot;file_id&quot;:&quot;{}&quot;", book_file.id)));
    assert!(html.contains("/islands/boot.js"));
    assert!(!html.contains("<script>"));

    let stream_req = Request::builder()
        .uri(format!("/api/books/{}/stream", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(stream_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/epub+zip"
    );
    assert!(res
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .contains("inline"));

    let chapter_req = Request::builder()
        .uri(format!("/api/books/{}/chapter/0", book_file.id))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(chapter_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["total_pages"], 1);
    assert!(json["html_content"]
        .as_str()
        .unwrap()
        .contains("Saville-row"));

    let non_existent_req = Request::builder()
        .uri(format!("/api/books/{}/chapter/0", uuid::Uuid::new_v4()))
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(non_existent_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_book_compression_endpoint() {
    let (test_app, book_file, _book_id) = setup_app().await;
    let app = test_app.router.clone();

    let compress_req = Request::builder()
        .uri(format!("/api/books/{}/compress", book_file.id))
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(compress_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();

    assert!(json["original_size_bytes"].as_u64().unwrap() > 0);
    assert!(json["compressed_size_bytes"].as_u64().unwrap() > 0);
    assert!(
        json["original_size_bytes"].as_u64().unwrap()
            >= json["compressed_size_bytes"].as_u64().unwrap()
    );

    let bad_compress_req = Request::builder()
        .uri(format!("/api/books/{}/compress", uuid::Uuid::new_v4()))
        .method("POST")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(bad_compress_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_update_book_metadata_endpoint() {
    let (test_app, _book_file, book_id) = setup_app().await;
    let app = test_app.router.clone();

    let patch_payload = serde_json::json!({
        "title": "Voyage au Centre de la Terre",
        "authors": "Jules Gabriel Verne",
        "description": "Exploration des profondeurs souterraines"
    });

    let patch_req = Request::builder()
        .uri(format!("/api/books/{}", book_id))
        .method("PATCH")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&patch_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(patch_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(json["title"], "Voyage au Centre de la Terre");
    assert_eq!(
        json["description"],
        "Exploration des profondeurs souterraines"
    );

    let bad_patch_req = Request::builder()
        .uri(format!("/api/books/{}", uuid::Uuid::new_v4()))
        .method("PATCH")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&patch_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(bad_patch_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
