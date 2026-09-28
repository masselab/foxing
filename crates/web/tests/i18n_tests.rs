mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::SmtpConfig;
use http_body_util::BodyExt;
use leptos::prelude::*;
use support::TestApp;
use tower::ServiceExt;
use web::components::devices_page::DevicesPage;
use web::components::layout::AppLayout;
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

    assert_eq!(Language::default(), Language::Fr);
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
    assert!(html_fr.contains("Liseuse / Kindle"));
    assert!(html_fr.contains("Tous"));

    let html_en = view! {
        <AppLayout books=vec![] lang=Language::En />
    }
    .to_html();

    assert!(html_en.contains("lang=\"en\""));
    assert!(html_en.contains("Add a book"));
    assert!(html_en.contains("Your library is empty"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("E-reader / Kindle"));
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

    let location = res.headers().get(header::LOCATION).unwrap().to_str().unwrap();
    assert_eq!(location, "/settings/devices");

    let set_cookie = res.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("calibre_lang=en"));
    assert!(set_cookie.contains("Max-Age=31536000"));

    let req_en = Request::builder()
        .uri("/")
        .header(header::COOKIE, "calibre_lang=en")
        .body(Body::empty())
        .unwrap();
    let res_en = app.router.clone().oneshot(req_en).await.unwrap();
    assert_eq!(res_en.status(), StatusCode::OK);
    let body_en = res_en.into_body().collect().await.unwrap().to_bytes();
    let html_en = String::from_utf8(body_en.to_vec()).unwrap();
    assert!(html_en.contains("Add a book"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("lang=\"en\""));

    let req_fr = Request::builder()
        .uri("/")
        .header(header::COOKIE, "calibre_lang=fr")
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
