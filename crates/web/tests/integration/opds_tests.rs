use crate::support::TestApp;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::prelude::*;
use domain::PasswordHasher;
use domain::{Book, BookFile, BookFormat, User, UserRole};
use http_body_util::BodyExt;
use infrastructure::auth::Argon2PasswordHasher;
use tower::ServiceExt;

#[tokio::test]
async fn test_opds_root_feed() {
    let test_app = TestApp::builder().language("fr").build().await;
    let app = test_app.router.clone();

    let response = app
        .oneshot(Request::builder().uri("/opds").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let content_type = response
        .headers()
        .get("content-type")
        .expect("content-type")
        .to_str()
        .expect("to_str");
    assert!(content_type.contains("application/atom+xml"));

    let body_bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8(body_bytes.to_vec()).unwrap();

    assert!(body_str.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));
    assert!(body_str.contains("<title>Bibliothèque Foxing</title>"));
    assert!(body_str.contains("/opds/books"));
    assert!(body_str.contains("/opds/recent"));
    assert!(body_str.contains("/opds/search"));
}

#[tokio::test]
async fn test_opds_books_and_recent_and_search_feeds() {
    let test_app = TestApp::new().await;
    let author_repo = test_app.author_repo.clone();
    let app = test_app.router.clone();

    let author = author_repo.get_or_create("Steve Klabnik").await.unwrap();

    let book = Book::new(
        "The Rust Programming Language".to_string(),
        vec![domain::Contributor::author(author.clone())],
        None,
        Some("covers/rust.jpg".to_string()),
    )
    .unwrap();
    test_app.state.book_repo.insert(&book).await.unwrap();

    let book_file = BookFile::new(
        book.id,
        BookFormat::Epub,
        "books/rust.epub".to_string(),
        1024,
    )
    .unwrap();
    crate::support::store_book_file(&test_app, &book_file).await;

    let res_books = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_books.status(), StatusCode::OK);
    let books_xml = String::from_utf8(
        res_books
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(books_xml.contains("<title>The Rust Programming Language</title>"));
    assert!(books_xml.contains("<name>Steve Klabnik</name>"));
    assert!(books_xml.contains(&format!("/opds/books/{}/download", book_file.id)));
    assert!(books_xml.contains(&format!("/opds/covers/{}", book.id)));
    assert!(!books_xml.contains("/api/"));

    let res_recent = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/recent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_recent.status(), StatusCode::OK);
    let recent_xml = String::from_utf8(
        res_recent
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(recent_xml.contains("<title>The Rust Programming Language</title>"));

    let res_search_hit = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/search?q=Rust")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_search_hit.status(), StatusCode::OK);
    let search_hit_xml = String::from_utf8(
        res_search_hit
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(search_hit_xml.contains("<title>The Rust Programming Language</title>"));

    let res_search_miss = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds/search?q=NonExistent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_search_miss.status(), StatusCode::OK);
    let search_miss_xml = String::from_utf8(
        res_search_miss
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(!search_miss_xml.contains("<title>The Rust Programming Language</title>"));
}

#[tokio::test]
async fn test_opds_basic_auth_protection() {
    let test_app = TestApp::new().await;
    let app = test_app.anonymous_router.clone();

    let user = User::new(
        "ereader_user",
        Argon2PasswordHasher::new()
            .hash_password("readersecret123")
            .await
            .unwrap(),
        UserRole::Member,
    )
    .unwrap();
    test_app.state.user_repo.save(&user).await.unwrap();

    let unauth_resp = app
        .clone()
        .oneshot(Request::builder().uri("/opds").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);
    let auth_header = unauth_resp
        .headers()
        .get("www-authenticate")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(auth_header.contains("Basic realm=\"Foxing Library\""));

    let wrong_auth = BASE64_STANDARD.encode("ereader_user:wrongpassword");
    let wrong_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Authorization", format!("Basic {wrong_auth}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_resp.status(), StatusCode::UNAUTHORIZED);

    let valid_auth = BASE64_STANDARD.encode("ereader_user:readersecret123");
    let valid_resp = app
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Authorization", format!("Basic {valid_auth}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(valid_resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_opds_html_portal_and_content_negotiation() {
    let test_app = TestApp::builder().language("fr").build().await;
    let author_repo = test_app.author_repo.clone();
    let app = test_app.router.clone();

    let author = author_repo.get_or_create("Test Author").await.unwrap();
    let book = Book::new(
        "Kindle Reader Guide".to_string(),
        vec![domain::Contributor::author(author.clone())],
        None,
        None,
    )
    .unwrap();
    test_app.state.book_repo.insert(&book).await.unwrap();

    let html_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Accept", "text/html,application/xhtml+xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html_content_type = html_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(html_content_type.contains("text/html"));
    let html_body = String::from_utf8(
        html_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(html_body.contains("Guide Amazon Kindle"));
    assert!(html_body.contains("Kindle Reader Guide"));

    let xml_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds")
                .header("Accept", "application/atom+xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(xml_resp.status(), StatusCode::OK);
    let xml_content_type = xml_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(xml_content_type.contains("application/atom+xml"));
    let xml_body = String::from_utf8(
        xml_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(xml_body.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));

    let query_xml_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/opds?format=xml")
                .header("Accept", "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(query_xml_resp.status(), StatusCode::OK);
    let query_content_type = query_xml_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(query_content_type.contains("application/atom+xml"));

    let kindle_resp = app
        .oneshot(
            Request::builder()
                .uri("/kindle")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kindle_resp.status(), StatusCode::OK);
    let kindle_body = String::from_utf8(
        kindle_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(kindle_body.contains("Guide Amazon Kindle"));
    assert!(kindle_body.contains("Kindle Reader Guide"));
}

#[tokio::test]
async fn opds_download_and_cover_aliases_serve_the_same_content_with_an_app_password() {
    let test_app = TestApp::new().await;
    let epub =
        crate::support::minimal_epub("Alias", "Author", "<html><body><p>Hi</p></body></html>");
    let file_id = crate::support::upload_epub(&test_app, epub).await;
    let admin = test_app
        .state
        .user_repo
        .get_by_username(crate::support::TEST_ADMIN_USERNAME)
        .await
        .unwrap()
        .unwrap();
    let issued = test_app
        .state
        .manage_app_passwords_use_case
        .create(&admin, "reader")
        .await
        .unwrap();
    let basic = BASE64_STANDARD.encode(format!(
        "{}:{}",
        crate::support::TEST_ADMIN_USERNAME,
        issued.secret.as_str()
    ));
    let fetch = |uri: String| {
        let app = test_app.anonymous_router.clone();
        let basic = basic.clone();
        async move {
            let response = app
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header("Authorization", format!("Basic {basic}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            (status, bytes)
        }
    };

    let (api_status, api_bytes) = fetch(format!("/api/books/{file_id}/download")).await;
    let (opds_status, opds_bytes) = fetch(format!("/opds/books/{file_id}/download")).await;

    assert_eq!(api_status, StatusCode::OK);
    assert_eq!(opds_status, StatusCode::OK);
    assert_eq!(api_bytes, opds_bytes);
    let book_file = test_app
        .state
        .file_repo
        .get_by_id(file_id)
        .await
        .unwrap()
        .unwrap();
    let (api_cover, _) = fetch(format!("/api/covers/{}", book_file.book_id)).await;
    let (opds_cover, _) = fetch(format!("/opds/covers/{}", book_file.book_id)).await;
    assert_eq!(api_cover, opds_cover);
}
