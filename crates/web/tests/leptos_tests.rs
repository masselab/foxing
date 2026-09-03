use chrono::Utc;
use domain::{BookFormat, BookSummary};
use leptos::prelude::*;
use uuid::Uuid;
use web::components::AppLayout;

#[test]
fn test_leptos_app_layout_ssr_rendering() {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();

    let book = BookSummary {
        id: book_id,
        title: "Le Comte de Monte-Cristo".to_string(),
        author_name: "Alexandre Dumas".to_string(),
        description: Some("Roman d'aventures".to_string()),
        cover_path: Some("library/Alexandre_Dumas/Monte_Cristo/cover.jpg".to_string()),
        formats: vec![BookFormat::Epub],
        file_ids: vec![file_id],
        created_at: Utc::now(),
    };

    let html = view! {
        <AppLayout books=vec![book] />
    }
    .to_html();

    assert!(html.contains("Le Comte de Monte-Cristo"));
    assert!(html.contains("Alexandre Dumas"));
    assert!(html.contains(&format!("/api/covers/{book_id}")));
    assert!(html.contains(&format!("/api/books/{file_id}/download")));
    assert!(html.contains("search-island"));
    assert!(html.contains("Ebook Server"));
}

#[test]
fn test_leptos_empty_state_rendering() {
    let html = view! {
        <AppLayout books=vec![] />
    }
    .to_html();

    assert!(html.contains("Votre bibliothèque est vide"));
    assert!(html.contains("search-island"));
}
