use chrono::Utc;
use domain::{BookFormat, BookSummary};
use leptos::prelude::*;
use uuid::Uuid;
use web::assets::APP_CSS;
use web::components::catalog_nav::CatalogScope;
use web::components::AppLayout;
use web::i18n::Language;

#[test]
fn test_leptos_app_layout_ssr_rendering() {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();

    let book = BookSummary {
        id: book_id,
        title: "Le Comte de Monte-Cristo".to_string(),
        contributors: vec![domain::Contributor::author(
            domain::Author::new("Alexandre Dumas").unwrap(),
        )],
        series: None,
        tags: Vec::new(),
        publication: domain::Publication::default(),
        description: Some("Roman d'aventures".to_string()),
        cover_path: Some("library/Alexandre_Dumas/Monte_Cristo/cover.jpg".to_string()),
        formats: vec![BookFormat::Epub],
        file_ids: vec![file_id],
        created_at: Utc::now(),
    };

    let html = view! {
        <AppLayout lang=Language::Fr books=vec![book] />
    }
    .to_html();

    assert!(html.contains("Le Comte de Monte-Cristo"));
    assert!(html.contains("Alexandre Dumas"));
    assert!(html.contains(&format!("/api/covers/{book_id}")));
    assert!(html.contains(&format!("/api/books/{file_id}/download")));
    assert!(html.contains("search-island"));
    assert!(html.contains("<span class=\"site-brand-name\">Foxing</span>"));
    assert_eq!(html.matches("<header").count(), 1);
    assert!(html.contains("class=\"book-card\""));
    assert!(html.contains(&format!("data-book-id=\"{book_id}\"")));
    assert!(html.contains("aria-label=\"Sélectionner des ebooks (EPUB ou PDF)\""));
    assert!(html.contains("aria-label=\"Rechercher des ebooks par titre ou auteur\""));
    assert!(html.contains("aria-label=\"Lancer la recherche\""));
    assert!(html.contains("aria-label=\"Télécharger Le Comte de Monte-Cristo (EPUB)\""));
    assert!(html.contains("<svg") && html.contains("class=\"icon\""));
    assert!(!html.contains("📥"));
    assert!(html.contains("<link rel=\"stylesheet\" href=\"/assets/app.css?v="));
    assert!(!html.contains("color: #000;"));
    assert!(APP_CSS.contains("--shadow-float"));
    assert!(APP_CSS.contains("--radius-sm"));
    assert!(APP_CSS.contains("--radius-md"));
    assert!(APP_CSS.contains("--radius-lg"));
    assert!(APP_CSS.contains(":focus-visible"));
    assert!(APP_CSS.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(APP_CSS.contains("@media (max-width: 640px)"));
    assert!(APP_CSS.contains("min-width: 0;"));
    assert!(APP_CSS.contains("flex-wrap: wrap;"));
    assert!(!APP_CSS.contains("color: #000;"));
}

#[test]
fn test_leptos_empty_state_rendering() {
    let html = view! {
        <AppLayout lang=Language::Fr books=vec![] />
    }
    .to_html();

    assert!(html.contains("Votre bibliothèque est vide"));
    assert!(html.contains("role=\"status\""));
    assert!(html.contains("aria-live=\"polite\""));
    assert!(html.contains("<span class=\"empty-icon\"><svg"));
    assert!(!html.contains("📚"));
    assert!(html.contains("search-island"));
}

#[test]
fn test_leptos_search_empty_state_rendering() {
    let html = view! {
        <AppLayout lang=Language::Fr books=vec![] scope=CatalogScope { query: Some("Fondation".to_string()), ..CatalogScope::default() } />
    }
    .to_html();

    assert!(html.contains("Aucun résultat trouvé"));
    assert!(html.contains("Aucun ebook ne correspond à votre recherche « Fondation »."));
    assert!(html.contains("role=\"status\""));
    assert!(html.contains("aria-live=\"polite\""));
    assert!(html.contains("<span class=\"empty-icon\"><svg"));
    assert!(!html.contains("🔍"));
}

#[test]
fn test_leptos_placeholder_cover_rendering() {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();

    let book = BookSummary {
        id: book_id,
        title: "Fondation".to_string(),
        contributors: vec![domain::Contributor::author(
            domain::Author::new("Isaac Asimov").unwrap(),
        )],
        series: None,
        tags: Vec::new(),
        publication: domain::Publication::default(),
        description: None,
        cover_path: None,
        formats: vec![BookFormat::Pdf],
        file_ids: vec![file_id],
        created_at: Utc::now(),
    };

    let html = view! {
        <AppLayout lang=Language::Fr books=vec![book] />
    }
    .to_html();

    assert!(html.contains("placeholder-cover"));
    assert!(html.contains("<span class=\"placeholder-title\">Fondation</span>"));
    assert!(html.contains("aria-label=\"Télécharger Fondation (PDF)\""));
}

#[test]
fn test_leptos_catalog_controls_and_modal_rendering() {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();

    let book = BookSummary {
        id: book_id,
        title: "Dune".to_string(),
        contributors: vec![domain::Contributor::author(
            domain::Author::new("Frank Herbert").unwrap(),
        )],
        series: None,
        tags: Vec::new(),
        publication: domain::Publication::default(),
        description: Some("Une épopée spatiale sur Arrakis".to_string()),
        cover_path: None,
        formats: vec![BookFormat::Epub],
        file_ids: vec![file_id],
        created_at: Utc::now(),
    };

    let html = view! {
        <AppLayout
            lang=Language::Fr
            books=vec![book]
            scope=CatalogScope {
                query: Some("Dune".to_string()),
                format: Some("epub".to_string()),
                sort: Some("title_asc".to_string()),
                ..CatalogScope::default()
            }
        />
    }
    .to_html();

    assert!(html.contains("id=\"upload-dropzone\""));
    assert!(html.contains("class=\"catalog-controls\""));
    assert!(html.contains("class=\"chip active\""));
    assert!(html.contains("EPUB"));
    assert!(html.contains("PDF"));
    assert!(html.contains("id=\"sort-select\""));
    assert!(!html.contains("btn-card-info"));
    assert!(html.contains("class=\"cover-wrapper\""));
    assert!(html.contains("tabindex=\"-1\" aria-hidden=\"true\""));
    assert!(html.contains(&format!("id=\"modal-{book_id}\"")));
    assert!(html.contains("class=\"book-modal-dialog\""));
    assert!(html.contains("Une épopée spatiale sur Arrakis"));
    assert!(html.contains("Frank Herbert"));
}

#[test]
fn test_leptos_format_empty_state_rendering() {
    let html = view! {
        <AppLayout lang=Language::Fr books=vec![] scope=CatalogScope { format: Some("pdf".to_string()), ..CatalogScope::default() } />
    }
    .to_html();

    assert!(html.contains("Aucun ebook pour ce format"));
    assert!(html.contains("Aucun livre n'est actuellement disponible au format PDF."));
}

fn clear_button_markup(html: &str) -> &str {
    let start = html
        .find("id=\"search-clear-btn\"")
        .expect("clear button rendered");
    let end = html[start..]
        .find("</button>")
        .expect("clear button closed");
    &html[start..start + end]
}

fn carries_hidden_attribute(markup: &str) -> bool {
    markup
        .split(|c: char| c.is_whitespace() || c == '>')
        .any(|token| token == "hidden" || token.starts_with("hidden="))
}

#[test]
fn test_leptos_live_search_markup_rendering() {
    let html_empty = view! {
        <AppLayout lang=Language::Fr books=vec![] />
    }
    .to_html();

    assert!(html_empty.contains("id=\"search-input\""));
    assert!(html_empty.contains("id=\"search-clear-btn\""));
    assert!(html_empty.contains("id=\"catalog-section\""));
    assert!(html_empty.contains("class=\"btn-search-clear\""));
    assert!(
        carries_hidden_attribute(clear_button_markup(&html_empty)),
        "{}",
        clear_button_markup(&html_empty)
    );

    let html_with_query = view! {
        <AppLayout lang=Language::Fr books=vec![] scope=CatalogScope { query: Some("test".to_string()), ..CatalogScope::default() } />
    }
    .to_html();

    assert!(
        !carries_hidden_attribute(clear_button_markup(&html_with_query)),
        "{}",
        clear_button_markup(&html_with_query)
    );
    assert!(html_with_query.contains("value=\"test\""));
}

#[test]
fn test_leptos_book_card_balanced_layout() {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();

    let book = BookSummary {
        id: book_id,
        title: "Dune".to_string(),
        contributors: vec![domain::Contributor::author(
            domain::Author::new("Frank Herbert").unwrap(),
        )],
        series: None,
        tags: Vec::new(),
        publication: domain::Publication::default(),
        description: Some("Chef-d'oeuvre SF".to_string()),
        cover_path: None,
        formats: vec![BookFormat::Epub],
        file_ids: vec![file_id],
        created_at: Utc::now(),
    };

    let html = view! {
        <AppLayout lang=Language::Fr books=vec![book] />
    }
    .to_html();

    assert!(html.contains("<p class=\"book-formats\">EPUB</p>"));
    assert!(!html.contains("card-actions"));
    assert!(html.contains("class=\"btn btn-primary btn-read-modal\""));
    assert!(html.contains("<link rel=\"stylesheet\" href=\"/assets/app.css?v="));
    assert!(APP_CSS.contains("grid-template-columns: repeat(2, minmax(0, 1fr));"));
}
