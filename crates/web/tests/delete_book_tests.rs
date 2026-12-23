mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::UserRole;
use http_body_util::BodyExt;
use std::io::Write;
use support::{session_cookie, TestApp};
use tower::ServiceExt;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

const ONE_BY_ONE_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn epub_with_cover(title: &str, author: &str, chapter_text: &str) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer
        .start_file("META-INF/container.xml", deflated)
        .unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    writer.start_file("OEBPS/content.opf", deflated).unwrap();
    writer
        .write_all(format!(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dc:identifier id="id">{title}</dc:identifier><dc:language>en</dc:language><meta name="cover" content="cover-image"/></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="cover-image" href="cover.png" media-type="image/png"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).as_bytes())
        .unwrap();
    writer.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
    writer
        .write_all(format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>{chapter_text}</p></body></html>"#).as_bytes())
        .unwrap();
    writer.start_file("OEBPS/cover.png", stored).unwrap();
    writer.write_all(ONE_BY_ONE_PNG).unwrap();
    writer.finish().unwrap().into_inner()
}

struct UploadedBook {
    book_id: Uuid,
    file_id: Uuid,
    file_path: std::path::PathBuf,
    cover_path: std::path::PathBuf,
    book_dir: std::path::PathBuf,
    author_dir: std::path::PathBuf,
}

async fn upload_fixture(app: &TestApp, epub: Vec<u8>) -> UploadedBook {
    let boundary = "delete-fixture-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"fixture.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").as_bytes());
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let json: serde_json::Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let book_id = Uuid::parse_str(json["id"].as_str().unwrap()).unwrap();
    let file_id = Uuid::parse_str(json["file_ids"][0].as_str().unwrap()).unwrap();
    let book = app
        .state
        .book_repo
        .get_by_id(book_id)
        .await
        .unwrap()
        .unwrap();
    let file = app
        .state
        .file_repo
        .get_by_id(file_id)
        .await
        .unwrap()
        .unwrap();
    let file_path = app
        .state
        .file_storage
        .get_local_path(&file.file_path)
        .unwrap();
    let cover_rel = book.cover_path.expect("cover must be extracted");
    let cover_path = app.state.file_storage.get_local_path(&cover_rel).unwrap();
    let book_dir = file_path.parent().unwrap().to_path_buf();
    let author_dir = book_dir.parent().unwrap().to_path_buf();
    assert!(file_path.exists());
    assert!(cover_path.exists());
    UploadedBook {
        book_id,
        file_id,
        file_path,
        cover_path,
        book_dir,
        author_dir,
    }
}

async fn body_text(response: axum::response::Response) -> String {
    String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap()
}

async fn get_status(app: &TestApp, uri: &str) -> StatusCode {
    app.router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn deleting_a_book_removes_it_from_every_route_and_from_disk_while_keeping_sibling_books() {
    let app = TestApp::builder().file_database().build().await;
    let first = upload_fixture(
        &app,
        epub_with_cover(
            "Vanishing Volume",
            "Shared Author",
            "Chapter of Vanishing Volume",
        ),
    )
    .await;
    let sibling = upload_fixture(
        &app,
        epub_with_cover(
            "Surviving Volume",
            "Shared Author",
            "Chapter of Surviving Volume",
        ),
    )
    .await;
    assert_eq!(first.author_dir, sibling.author_dir);

    let view_id = Uuid::new_v4();
    let redirect = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/books/{}/chapter-html/0?view={view_id}",
                    first.file_id
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    let granted_url = redirect
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    assert_eq!(get_status(&app, &granted_url).await, StatusCode::OK);
    assert_eq!(
        get_status(
            &app,
            &format!("/api/books/{}/reader-position/{view_id}", first.file_id)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(&app, &format!("/api/books/{}/download", first.file_id)).await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(&app, &format!("/api/books/{}/stream", first.file_id)).await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(&app, &format!("/api/covers/{}", first.book_id)).await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(&app, &format!("/reader/{}", first.file_id)).await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(&app, &format!("/api/books/{}/chapter/0", first.file_id)).await,
        StatusCode::OK
    );
    assert_eq!(
        get_status(
            &app,
            &format!("/api/books/{}/content/OEBPS/ch1.xhtml", first.file_id)
        )
        .await,
        StatusCode::OK
    );

    let delete_response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/books/{}", first.book_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);

    assert!(!first.file_path.exists());
    assert!(!first.cover_path.exists());
    assert!(!first.book_dir.exists());
    assert!(sibling.author_dir.exists());
    assert!(sibling.file_path.exists());
    assert!(sibling.cover_path.exists());

    for gone_uri in [
        format!("/api/books/{}/download", first.file_id),
        format!("/api/books/{}/stream", first.file_id),
        format!("/api/covers/{}", first.book_id),
        format!("/reader/{}", first.file_id),
        format!("/api/books/{}/chapter/0", first.file_id),
        format!("/api/books/{}/chapter-html/0", first.file_id),
        format!("/api/books/{}/content/OEBPS/ch1.xhtml", first.file_id),
        format!("/api/books/{}/reader-position/{view_id}", first.file_id),
        granted_url,
    ] {
        assert_eq!(
            get_status(&app, &gone_uri).await,
            StatusCode::NOT_FOUND,
            "{gone_uri} must return 404 after deletion"
        );
    }

    for list_uri in [
        "/",
        "/fragments/books",
        "/api/books",
        "/api/books?q=Vanishing",
        "/opds/books",
        "/opds/recent",
        "/opds/search?q=Vanishing",
    ] {
        let (status, text) = app.get_text(list_uri).await;
        assert_eq!(status, StatusCode::OK, "{list_uri}");
        assert!(
            !text.contains("Vanishing Volume"),
            "{list_uri} still mentions deleted book"
        );
        assert!(
            !text.contains(&first.book_id.to_string()),
            "{list_uri} still carries deleted book id"
        );
    }

    let (status, surviving_catalog) = app.get_text("/api/books").await;
    assert_eq!(status, StatusCode::OK);
    assert!(surviving_catalog.contains("Surviving Volume"));
    assert_eq!(app.author_repo.list_all().await.unwrap().len(), 1);
    assert_eq!(app.state.content_reader.package_cache_usage().packages, 0);

    let second_delete = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/books/{}", first.book_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second_delete.status(), StatusCode::NOT_FOUND);

    let unknown_delete = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/books/{}", Uuid::new_v4()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown_delete.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn form_delete_works_without_islands_removes_orphan_author_and_shows_confirmation() {
    let app = TestApp::builder().file_database().build().await;
    let book = upload_fixture(
        &app,
        epub_with_cover("Solo Book", "Sole Author", "Chapter of Solo Book"),
    )
    .await;

    let (status, catalog_html) = app.get_text("/").await;
    assert_eq!(status, StatusCode::OK);
    let delete_action = format!("action=\"/api/books/{}/delete\"", book.book_id);
    assert!(
        catalog_html.contains("modal-delete-disclosure"),
        "missing confirmation disclosure"
    );
    assert!(
        catalog_html.contains(&delete_action),
        "missing form delete action"
    );
    let form_start = catalog_html.find(&delete_action).unwrap();
    let form_end = form_start + catalog_html[form_start..].find("</form>").unwrap();
    let form_markup = &catalog_html[form_start..form_end];
    assert!(form_markup.contains("type=\"submit\""), "{form_markup}");
    assert!(
        !form_markup.contains("disabled"),
        "form submit must work without islands: {form_markup}"
    );

    let delete_form = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/delete", book.book_id))
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(delete_form.status(), StatusCode::SEE_OTHER);
    let location = delete_form
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(location, "/?status=deleted");

    assert!(!book.file_path.exists());
    assert!(!book.cover_path.exists());
    assert!(!book.book_dir.exists());
    assert!(!book.author_dir.exists());
    assert!(app.author_repo.list_all().await.unwrap().is_empty());

    let english = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(&location)
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .header(header::COOKIE, "foxing_lang=en")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(english.status(), StatusCode::OK);
    let english_html = body_text(english).await;
    assert!(english_html.contains("alert-success"));
    assert!(english_html.contains("Book removed from the library."));
    assert!(!english_html.contains("Solo Book"));

    let french = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(&location)
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .header(header::COOKIE, "foxing_lang=fr")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(french.status(), StatusCode::OK);
    let french_html = body_text(french).await;
    assert!(french_html.contains("Le livre a été supprimé de la bibliothèque."));

    let repeat_form = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/delete", book.book_id))
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(repeat_form.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn non_admin_cannot_delete_a_book_or_see_the_delete_control() {
    let app = TestApp::builder().file_database().build().await;
    let book = upload_fixture(
        &app,
        epub_with_cover(
            "Protected Book",
            "Guarded Author",
            "Chapter of Protected Book",
        ),
    )
    .await;

    app.state
        .create_user_use_case
        .execute("reader_member", "member-password", UserRole::Member)
        .await
        .unwrap();
    let issued = app
        .state
        .login_use_case
        .execute("reader_member", "member-password")
        .await
        .unwrap();
    let member_cookie = session_cookie(issued.token.as_str());

    let api_refusal = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/books/{}", book.book_id))
                .header(header::COOKIE, &member_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api_refusal.status(), StatusCode::FORBIDDEN);

    let form_refusal = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/delete", book.book_id))
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .header(header::COOKIE, &member_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(form_refusal.status(), StatusCode::FORBIDDEN);

    let member_catalog = app
        .anonymous_router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::COOKIE, &member_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(member_catalog.status(), StatusCode::OK);
    let member_html = body_text(member_catalog).await;
    assert!(member_html.contains("Protected Book"));
    assert!(!member_html.contains("modal-delete-disclosure"));
    assert!(!member_html.contains(&format!("/api/books/{}/delete", book.book_id)));

    assert!(app
        .state
        .book_repo
        .get_by_id(book.book_id)
        .await
        .unwrap()
        .is_some());
    assert!(book.file_path.exists());
    assert!(book.cover_path.exists());
}

async fn delete_from(app: &TestApp, book: &UploadedBook, referer: &str) -> String {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/books/{}/delete", book.book_id))
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .header(header::HOST, "library.example")
                .header(header::REFERER, referer)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER, "{referer}");
    response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn form_delete_returns_to_the_catalog_view_it_was_sent_from() {
    let app = TestApp::builder().file_database().build().await;
    let anchor = Uuid::new_v4();
    for (index, (view, expected)) in [
        (
            "/?q=caf%C3%A9+noir&format=epub&sort=title_asc&tag=a%26b".to_string(),
            "/?q=caf%C3%A9+noir&format=epub&sort=title_asc&tag=a%26b&status=deleted",
        ),
        (
            format!("/?sort=author_asc&page=2&after={anchor}&per_page=5"),
            "/?sort=author_asc&page=2&per_page=5&status=deleted",
        ),
        (
            "/?status=deleted&uploaded=3&upload_error=type&sort=title_desc".to_string(),
            "/?sort=title_desc&status=deleted",
        ),
        ("/".to_string(), "/?status=deleted"),
        ("/account?sort=title_asc".to_string(), "/?status=deleted"),
    ]
    .into_iter()
    .enumerate()
    {
        let title = format!("Doomed {index}");
        let book = upload_fixture(&app, epub_with_cover(&title, "Sole Author", &title)).await;
        let location = delete_from(&app, &book, &format!("http://library.example{view}")).await;
        assert_eq!(location, expected, "{view}");
    }
}

#[tokio::test]
async fn deleting_the_only_book_of_the_last_page_shows_the_page_before_it() {
    let app = TestApp::builder().file_database().build().await;
    let mut books = Vec::new();
    for title in ["Alpha", "Beta", "Gamma"] {
        books.push(upload_fixture(&app, epub_with_cover(title, "Sole Author", title)).await);
    }
    let referer = "http://library.example/?sort=title_asc&page=3&per_page=1";
    let location = delete_from(&app, &books[2], referer).await;

    let moved = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(&location)
                .header(header::ACCEPT, BROWSER_ACCEPT)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(moved.status(), StatusCode::SEE_OTHER);
    let last_page = moved.headers()[header::LOCATION].to_str().unwrap();
    assert_eq!(
        last_page,
        "/?sort=title_asc&page=2&per_page=1&status=deleted"
    );
    let (status, html) = app.get_text(last_page).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("alert-success"));
    assert!(html.contains("Beta"));
}

#[tokio::test]
async fn deleting_the_last_book_of_a_filter_does_not_claim_the_library_is_empty() {
    let app = TestApp::builder()
        .language("fr")
        .file_database()
        .build()
        .await;
    upload_fixture(&app, epub_with_cover("Kept", "Other Author", "Kept")).await;
    let book = upload_fixture(&app, epub_with_cover("Solo", "Sole Author", "Solo")).await;
    let referer = "http://library.example/?author=Sole+Author";
    let location = delete_from(&app, &book, referer).await;
    let (status, html) = app.get_text(&location).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("Aucun résultat trouvé"));
    assert!(!html.contains("Votre bibliothèque est vide"));
}
