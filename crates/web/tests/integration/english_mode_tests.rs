use crate::support::TestApp;
use axum::body::Body;
use axum::http::{header, Request};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn body_with_language(app: &TestApp, request: Request<Body>) -> String {
    let response = app.router.clone().oneshot(request).await.unwrap();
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

fn english_get(uri: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::COOKIE, "foxing_lang=en")
        .header(header::ACCEPT, "application/atom+xml")
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn catalog_format_filter_labels_are_english() {
    let app = TestApp::new().await;
    let page = body_with_language(&app, english_get("/")).await;
    assert!(page.contains("aria-label=\"EPUB format only\""));
    assert!(page.contains("aria-label=\"PDF format only\""));
    assert!(!page.contains("uniquement"));
}

#[tokio::test]
async fn catalog_control_labels_use_the_punctuation_of_each_language() {
    let app = TestApp::new().await;
    let english = body_with_language(&app, english_get("/")).await;
    assert!(english.contains(">Format:</span>"), "{english}");
    assert!(english.contains(">Sort by:</label>"), "{english}");
    assert!(!english.contains("Format :"));
    assert!(!english.contains("Sort by :"));

    let french = Request::builder()
        .uri("/")
        .header(header::COOKIE, "foxing_lang=fr")
        .body(Body::empty())
        .unwrap();
    let french = body_with_language(&app, french).await;
    assert!(french.contains(">Format :</span>"), "{french}");
    assert!(french.contains(">Trier par :</label>"), "{french}");
}

#[tokio::test]
async fn opds_feed_titles_follow_the_language() {
    let app = TestApp::new().await;
    for uri in ["/opds", "/opds/books", "/opds/recent", "/opds/search?q=x"] {
        let feed = body_with_language(&app, english_get(uri)).await;
        for french in [
            "Bibliothèque",
            "Tous les livres",
            "Récemment",
            "Recherche",
            "Accueil",
            "Parcourir",
        ] {
            assert!(!feed.contains(french), "{uri} still says {french}: {feed}");
        }
    }
    let root = body_with_language(&app, english_get("/opds")).await;
    assert!(root.contains("Foxing Library"));
    assert!(root.contains("All books"));
    assert!(root.contains("Recently added"));

    let french = Request::builder()
        .uri("/opds")
        .header(header::ACCEPT_LANGUAGE, "fr-FR,fr;q=0.9")
        .body(Body::empty())
        .unwrap();
    assert!(body_with_language(&app, french)
        .await
        .contains("Bibliothèque Foxing"));
}

#[tokio::test]
async fn smtp_test_success_message_is_english() {
    let app = TestApp::new().await;
    let payload = serde_json::json!({
        "test_recipient": "reader@kindle.com",
        "override_config": {
            "host": "smtp.example.com",
            "port": 587,
            "username": "sender@example.com",
            "password": "secret",
            "encryption": "STARTTLS",
            "sender_email": "sender@example.com",
            "sender_name": "Foxing"
        }
    });
    let request = Request::builder()
        .method("POST")
        .uri("/api/settings/smtp/test")
        .header(header::COOKIE, "foxing_lang=en")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap();
    let body = body_with_language(&app, request).await;
    assert!(
        body.contains("Test email sent to 'reader@kindle.com'."),
        "{body}"
    );
}

fn page_get(uri: &str, language: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .header(
            header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn english_pages_show_no_french_placeholders() {
    let app = TestApp::new().await;
    for uri in ["/", "/settings/devices", "/settings/smtp"] {
        let page = body_with_language(&app, page_get(uri, "en")).await;
        for french in [
            "votre.adresse@",
            "votre_nom@",
            "nom@kindle.com",
            "destinataire@",
            "lecteur_alpha",
        ] {
            assert!(!page.contains(french), "{uri} shows {french}: {page:.8000}");
        }
    }
}

#[tokio::test]
async fn french_pages_show_no_english_labels() {
    let app = TestApp::new().await;
    let file_id = crate::support::upload_epub(
        &app,
        crate::support::minimal_epub("Livre", "Autrice", "<p>Texte</p>"),
    )
    .await;
    let reader = body_with_language(&app, page_get(&format!("/reader/{file_id}"), "fr")).await;
    for english in ["aria-label=\"Theme\"", "title=\"EPUB Reader\""] {
        assert!(
            !reader.contains(english),
            "the reader shows {english}: {reader:.8000}"
        );
    }
    let smtp = body_with_language(&app, page_get("/settings/smtp", "fr")).await;
    assert!(!smtp.contains(">None</option>"), "{smtp:.8000}");
}
