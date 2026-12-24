use crate::support::TestApp;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::SmtpConfig;
use http_body_util::BodyExt;
use leptos::prelude::*;
use tower::ServiceExt;
use web::components::devices_page::DevicesPage;
use web::components::layout::AppLayout;
use web::components::opds_portal::OpdsPortalPage;
use web::components::smtp_page::SmtpPage;
use web::i18n::Language;

#[test]
fn test_language_enum_helpers() {
    assert_eq!(Language::from_code("fr"), Some(Language::Fr));
    assert_eq!(Language::from_code("FR"), Some(Language::Fr));
    assert_eq!(Language::from_code("fr-FR"), Some(Language::Fr));
    assert_eq!(Language::from_code("en"), Some(Language::En));
    assert_eq!(Language::from_code("EN"), Some(Language::En));
    assert_eq!(Language::from_code("en-US"), Some(Language::En));
    assert_eq!(Language::from_code("de"), None);

    assert_eq!(Language::Fr.as_str(), "fr");
    assert_eq!(Language::En.as_str(), "en");

    assert_eq!(Language::Fr.toggle(), Language::En);
    assert_eq!(Language::En.toggle(), Language::Fr);

    assert_eq!(Language::Fr.toggle_label(), "EN");
    assert_eq!(Language::En.toggle_label(), "FR");

    assert_eq!(Language::default(), Language::En);
}

#[test]
fn test_app_layout_bilingual_rendering() {
    let html_fr = view! {
        <AppLayout books=vec![] lang=Language::Fr />
    }
    .to_html();

    assert!(html_fr.contains("lang=\"fr\""));
    assert!(html_fr.contains("Ajouter un livre"));
    assert!(html_fr.contains("Votre bibliothèque est vide"));
    assert!(html_fr.contains("Paramètres"));
    assert!(html_fr.contains("Liseuse"));
    assert!(html_fr.contains("Navigation principale"));
    assert!(html_fr.contains("Tous"));

    let html_en = view! {
        <AppLayout books=vec![] lang=Language::En />
    }
    .to_html();

    assert!(html_en.contains("lang=\"en\""));
    assert!(html_en.contains("Add book"));
    assert!(html_en.contains("Your library is empty"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("E-reader"));
    assert!(html_en.contains("Main navigation"));
    assert!(html_en.contains("All"));
}

#[test]
fn test_smtp_page_bilingual_rendering() {
    let empty_smtp: Option<SmtpConfig> = None;

    let html_fr = view! {
        <SmtpPage config=empty_smtp.clone() saved=false lang=Language::Fr />
    }
    .to_html();
    assert!(html_fr.contains("Paramètres du Serveur SMTP"));
    assert!(html_fr.contains("Enregistrer la configuration"));

    let html_en = view! {
        <SmtpPage config=empty_smtp saved=false lang=Language::En />
    }
    .to_html();
    assert!(html_en.contains("SMTP Server Settings"));
    assert!(html_en.contains("Save configuration"));
}

#[test]
fn test_devices_page_bilingual_rendering() {
    let html_fr = view! {
        <DevicesPage devices=vec![] lang=Language::Fr />
    }
    .to_html();
    assert!(html_fr.contains("Mes Liseuses"));
    assert!(html_fr.contains("Ajouter la liseuse"));

    let html_en = view! {
        <DevicesPage devices=vec![] lang=Language::En />
    }
    .to_html();
    assert!(html_en.contains("My E-Readers"));
    assert!(html_en.contains("Add e-reader"));
    assert!(html_en.contains("No e-readers registered"));
    assert!(html_en.contains("<title>Device management"));
    assert!(html_fr.contains("<title>Gestion des Liseuses"));
}

#[test]
fn test_file_pickers_speak_the_page_language() {
    use web::components::import_page::ImportPage;
    use web::components::SettingsPage;

    let plugins_fr = view! {
        <SettingsPage plugins=vec![] lang=Language::Fr upload_allowed=true />
    }
    .to_html();
    assert!(plugins_fr.contains("Choisir un fichier"));
    assert!(plugins_fr.contains("Aucun fichier choisi"));
    assert!(plugins_fr.contains("class=\"file-picker-input\""));
    assert!(plugins_fr.contains("name=\"plugin_file\""));

    let import_en = view! {
        <ImportPage lang=Language::En status=None error_msg=None report=None />
    }
    .to_html();
    assert!(import_en.contains("Choose a file"));
    assert!(import_en.contains("No file chosen"));
    assert!(import_en.contains("accept=\".db,.zip\""));
}

#[test]
fn test_delete_buttons_render_disabled_until_the_island_hydrates() {
    let device =
        domain::Device::new("Kobo Libra", "libra@kobo.com", domain::DeviceKind::Kobo).unwrap();
    let html = view! { <DevicesPage devices=vec![device] lang=Language::En /> }.to_html();

    let island_start = html
        .find("data-component=\"DeleteButton_")
        .expect("delete island rendered");
    let button_start = island_start
        + html[island_start..]
            .find("<button")
            .expect("button inside the island");
    let button_end = button_start + html[button_start..].find('>').expect("button tag closed");
    let button_tag = &html[button_start..button_end];
    assert!(
        button_tag.contains("disabled"),
        "delete must stay inert before hydration: {button_tag}"
    );
    assert!(button_tag.contains("type=\"submit\""));
    assert!(html.contains("Do you really want to delete this e-reader?"));
}

#[test]
fn test_standalone_pages_apply_the_saved_theme() {
    use web::components::import_page::ImportPage;
    use web::components::login_page::LoginPage;

    let pages = [
        view! { <DevicesPage devices=vec![] lang=Language::En /> }.to_html(),
        view! { <SmtpPage config=None saved=false lang=Language::En /> }.to_html(),
        view! { <LoginPage lang=Language::En next="/".to_string() error=None /> }.to_html(),
        view! { <ImportPage lang=Language::En status=None error_msg=None report=None /> }.to_html(),
        view! { <OpdsPortalPage books=vec![] lang=Language::En kindle_address="http://localhost/kindle".to_string() /> }.to_html(),
    ];
    for html in pages {
        assert!(html.contains("<script src=\"/assets/theme-init.js\"></script>"));
    }
}

#[tokio::test]
async fn test_set_language_endpoint_and_cookie_negotiation() {
    let app = TestApp::new().await;

    let req = Request::builder()
        .uri("/set-language?lang=en&return_to=/settings/devices")
        .body(Body::empty())
        .unwrap();

    let res = app.router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    let location = res
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(location, "/settings/devices");

    let set_cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(set_cookie.contains("foxing_lang=en"));
    assert!(set_cookie.contains("Max-Age=31536000"));

    let req_en = Request::builder()
        .uri("/")
        .header(header::COOKIE, "foxing_lang=en")
        .body(Body::empty())
        .unwrap();
    let res_en = app.router.clone().oneshot(req_en).await.unwrap();
    assert_eq!(res_en.status(), StatusCode::OK);
    let body_en = res_en.into_body().collect().await.unwrap().to_bytes();
    let html_en = String::from_utf8(body_en.to_vec()).unwrap();
    assert!(html_en.contains("Add book"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("lang=\"en\""));

    let req_fr = Request::builder()
        .uri("/")
        .header(header::COOKIE, "foxing_lang=fr")
        .body(Body::empty())
        .unwrap();
    let res_fr = app.router.clone().oneshot(req_fr).await.unwrap();
    assert_eq!(res_fr.status(), StatusCode::OK);
    let body_fr = res_fr.into_body().collect().await.unwrap().to_bytes();
    let html_fr = String::from_utf8(body_fr.to_vec()).unwrap();
    assert!(html_fr.contains("Ajouter un livre"));
    assert!(html_fr.contains("Paramètres"));
    assert!(html_fr.contains("lang=\"fr\""));
}

#[test]
fn test_opds_portal_renders_fully_in_english() {
    let book = domain::BookSummary {
        id: uuid::Uuid::new_v4(),
        title: "Portal Fixture".to_string(),
        contributors: vec![domain::Contributor::author(
            domain::Author::new("Portal Author").unwrap(),
        )],
        series: None,
        tags: Vec::new(),
        publication: domain::Publication::default(),
        description: None,
        cover_path: None,
        formats: vec![domain::BookFormat::Epub],
        file_ids: vec![uuid::Uuid::new_v4()],
        created_at: chrono::Utc::now(),
    };

    let html = view! {
        <OpdsPortalPage books=vec![book] lang=Language::En kindle_address="http://localhost/kindle".to_string() />
    }
    .to_html();

    assert!(html.contains("lang=\"en\""));
    for english in [
        "E-Reader &amp; OPDS Sync — Foxing",
        "Main navigation",
        "E-reader",
        "Library",
        "Amazon Kindle Guide",
        "Method 1: Direct download from the Kindle web browser (Recommended)",
        "Web Browser",
        "In the Kindle browser, type this address: ",
        "Method 2: Wireless delivery by email (Send-to-Kindle)",
        "your_name@kindle.com",
        "OPDS Feed for Mobile Apps",
        "OPDS feed URL",
        "Copy OPDS URL",
        "Raw XML feed",
        "URL copied to the clipboard!",
        "Available Books (Direct Download)",
        "Download EPUB: Portal Fixture",
        "Download EPUB",
    ] {
        assert!(html.contains(english), "missing English text: {english}");
    }
    for french in [
        "Synchronisation",
        "Retour au catalogue",
        "Bibliothèque",
        "Guide Amazon",
        "Méthode",
        "Navigateur",
        "Tapez",
        "Appuyez",
        "votre_nom",
        "Flux OPDS",
        "Copier",
        "presse-papier",
        "Livres Disponibles",
        "Téléchargez",
        "Télécharger",
        "au format",
        "Liseuse",
    ] {
        assert!(!html.contains(french), "leftover French text: {french}");
    }
}

fn soft_breaks_removed(message: &str) -> String {
    message.replace("=\n", "")
}

async fn post_as(
    app: &TestApp,
    uri: &str,
    language: &str,
    content_type: &str,
    body: String,
) -> StatusCode {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::COOKIE, format!("foxing_lang={language}"))
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT, "application/json")
        .body(Body::from(body))
        .unwrap();
    app.router.clone().oneshot(request).await.unwrap().status()
}

fn sink_config(sink: &crate::support::smtp_sink::SmtpSink) -> serde_json::Value {
    serde_json::json!({
        "host": "127.0.0.1",
        "port": sink.port,
        "username": "sink-user",
        "password": "sink-pass",
        "encryption": "none",
        "sender_email": "library@example.com",
        "sender_name": "Foxing"
    })
}

async fn smtp_test_email_in(language: &str) -> String {
    let sink = crate::support::smtp_sink::SmtpSink::start().await;
    let app = TestApp::builder().smtp_delivery().build().await;
    let payload = serde_json::json!({ "test_recipient": "reader@example.com", "override_config": sink_config(&sink) });
    let status = post_as(
        &app,
        "/api/settings/smtp/test",
        language,
        "application/json",
        payload.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let messages = sink.messages();
    assert_eq!(messages.len(), 1, "{messages:?}");
    soft_breaks_removed(&messages[0])
}

async fn delivery_email_in(language: &str) -> String {
    let sink = crate::support::smtp_sink::SmtpSink::start().await;
    let app = TestApp::builder()
        .smtp_delivery()
        .file_database()
        .build()
        .await;
    let form = format!(
        "host=127.0.0.1&port={}&username=sink-user&password=sink-pass&encryption=None&sender_email=library%40example.com&sender_name=Foxing",
        sink.port
    );
    let saved = post_as(
        &app,
        "/settings/smtp",
        language,
        "application/x-www-form-urlencoded",
        form,
    )
    .await;
    assert_eq!(saved, StatusCode::SEE_OTHER);
    let file_id = crate::support::upload_epub(
        &app,
        crate::support::minimal_epub("Harbour Lights", "Ida Bell", "<p>chapter</p>"),
    )
    .await;
    let payload = serde_json::json!({ "recipient_email": "reader@kindle.com" });
    let status = post_as(
        &app,
        &format!("/api/books/{file_id}/send-to-device"),
        language,
        "application/json",
        payload.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let messages = sink.wait_for_messages(1).await;
    assert_eq!(messages.len(), 1, "{messages:?}");
    soft_breaks_removed(&messages[0])
}

#[tokio::test]
async fn the_smtp_test_email_is_written_in_the_language_of_the_user_who_sends_it() {
    let english = smtp_test_email_in("en").await;
    assert!(
        english.contains("Subject: SMTP configuration test - Foxing"),
        "{english}"
    );
    assert!(
        english.contains("Congratulations! The SMTP connection"),
        "{english}"
    );
    assert!(
        !english.contains("Félicitations") && !english.contains("F=C3=A9licitations"),
        "{english}"
    );

    let french = smtp_test_email_in("fr").await;
    assert!(
        french.contains("Subject: Test de configuration SMTP - Foxing"),
        "{french}"
    );
    assert!(!french.contains("Congratulations"), "{french}");
}

#[tokio::test]
async fn the_book_delivery_email_is_written_in_the_language_of_the_user_who_sends_it() {
    let english = delivery_email_in("en").await;
    assert!(
        english.contains("Subject: Ebook: Harbour Lights"),
        "{english}"
    );
    assert!(
        english.contains("Please find attached the ebook 'Harbour Lights' sent from Foxing."),
        "{english}"
    );
    assert!(!english.contains("Veuillez"), "{english}");

    let french = delivery_email_in("fr").await;
    assert!(french.contains("Veuillez trouver ci-joint"), "{french}");
    assert!(!french.contains("Please find attached"), "{french}");
}
