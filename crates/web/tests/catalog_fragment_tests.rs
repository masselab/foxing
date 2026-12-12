mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use domain::Book;
use http_body_util::BodyExt;
use support::TestApp;
use tower::ServiceExt;
use web::components::catalog_nav::{catalog_url, CATALOG_PAGE_SIZE};

async fn seed_books(app: &TestApp, count: u32) {
    let author = app.author_repo.get_or_create("Pager Author").await.unwrap();
    for index in 0..count {
        let book = Book::new(
            format!("Livre {index:03}"),
            vec![domain::Contributor::author(author.clone())],
            None,
            None,
        )
        .unwrap();
        app.state.book_repo.insert(&book).await.unwrap();
    }
}

async fn body_of(app: &TestApp, uri: &str) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn fragment_returns_server_rendered_page_with_pager() {
    let app = TestApp::new().await;
    seed_books(&app, CATALOG_PAGE_SIZE + 2).await;

    let (status, first) = body_of(&app, "/fragments/books?sort=title_asc").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        first.starts_with("<section id=\"catalog-section\""),
        "{}",
        &first[..80]
    );
    assert!(!first.contains("<html"));
    assert_eq!(
        first.matches("class=\"book-card").count(),
        CATALOG_PAGE_SIZE as usize
    );
    assert!(first.contains("Page 1 sur 2"));
    let next = pager_link(&first, "next");
    assert!(next.starts_with("/?sort=title_asc&page=2&after="), "{next}");

    for second_page in [
        next.replacen('/', "/fragments/books", 1),
        "/fragments/books?sort=title_asc&page=2".to_string(),
    ] {
        let (_, second) = body_of(&app, &second_page).await;
        assert_eq!(
            second.matches("class=\"book-card").count(),
            2,
            "{second_page}"
        );
        assert_eq!(pager_link(&second, "prev"), "/?sort=title_asc");
        assert!(!second.contains("rel=\"next\""));
    }
}

fn pager_link(html: &str, rel: &str) -> String {
    let marker = format!("rel=\"{rel}\" href=\"");
    let start = html
        .find(&marker)
        .unwrap_or_else(|| panic!("no {rel} link in {html}"))
        + marker.len();
    let end = start + html[start..].find('"').unwrap();
    html[start..end].replace("&amp;", "&")
}

#[tokio::test]
async fn index_page_paginates_and_empty_search_renders_server_empty_state() {
    let app = TestApp::new().await;
    seed_books(&app, CATALOG_PAGE_SIZE + 1).await;

    let (_, index) = body_of(&app, "/").await;
    assert_eq!(
        index.matches("class=\"book-card").count(),
        CATALOG_PAGE_SIZE as usize
    );
    assert!(index.contains("class=\"catalog-pager\""));

    let (_, empty) = body_of(&app, "/fragments/books?q=introuvable").await;
    assert!(empty.contains("empty-state"));
    assert!(empty.contains("introuvable"));
    assert!(!empty.contains("catalog-pager"));

    let (status, _) = body_of(&app, "/fragments/books?page=0").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn catalog_urls_encode_utf8_bytes() {
    assert_eq!(
        catalog_url("/", Some("été"), None, None, 1),
        "/?q=%C3%A9t%C3%A9"
    );
    assert_eq!(
        catalog_url("/", Some("a b"), Some("pdf"), Some("title_asc"), 3),
        "/?q=a+b&format=pdf&sort=title_asc&page=3"
    );
    assert_eq!(catalog_url("/", None, Some("all"), Some("recent"), 1), "/");
}

#[tokio::test]
async fn pager_links_keep_a_custom_page_size() {
    let app = TestApp::new().await;
    seed_books(&app, 9).await;

    let (_, page) = body_of(&app, "/?per_page=3&page=2&lang=en").await;
    assert!(page.contains("Page 2 of 3"), "{page}");
    assert_eq!(pager_link(&page, "prev"), "/?per_page=3");
    let next = pager_link(&page, "next");
    assert!(
        next.starts_with("/?page=3&after=") && next.ends_with("&per_page=3"),
        "{next}"
    );

    let (_, default_size) = body_of(
        &app,
        &format!("/fragments/books?per_page={CATALOG_PAGE_SIZE}"),
    )
    .await;
    assert!(!default_size.contains("per_page="));
}

#[tokio::test]
async fn page_past_the_end_says_so_and_links_back_to_the_last_page() {
    let app = TestApp::new().await;
    seed_books(&app, 9).await;

    let (status, past) = body_of(&app, "/fragments/books?per_page=3&page=7&lang=en").await;
    assert_eq!(status, StatusCode::OK);
    assert!(past.contains("No books on this page"), "{past}");
    assert!(past.contains("href=\"/?page=3&amp;per_page=3\""), "{past}");
    assert!(!past.contains("Your library is empty"));
    assert!(!past.contains("catalog-pager"));

    let (_, french) = body_of(&app, "/fragments/books?page=2&lang=fr").await;
    assert!(french.contains("Aucun livre sur cette page"), "{french}");
    assert!(french.contains("href=\"/\""), "{french}");
}

fn island_components(html: &str) -> Vec<String> {
    html.split("data-component=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn every_island_a_catalog_swap_can_bring_is_released_by_the_next_swap() {
    let empty_app = TestApp::new().await;
    let filled_app = TestApp::new().await;
    seed_books(&filled_app, 3).await;
    let mut fragments = Vec::new();
    for (app, uri) in [
        (&empty_app, "/fragments/books"),
        (&filled_app, "/fragments/books"),
        (&filled_app, "/fragments/books?q=introuvable"),
        (&filled_app, "/fragments/books?format=pdf"),
        (&filled_app, "/fragments/books?page=9"),
    ] {
        let (status, fragment) = body_of(app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(
            fragment.starts_with("<section id=\"catalog-section\""),
            "{uri}: {fragment}"
        );
        fragments.push(fragment);
    }
    let [empty_library, grid, ..] = fragments.as_slice() else {
        unreachable!()
    };

    let empty_islands = island_components(empty_library);
    assert!(
        empty_islands
            .iter()
            .any(|name| name.starts_with("AddBookButton_")),
        "{empty_library}"
    );
    let grid_islands = island_components(grid);
    assert_eq!(
        grid_islands
            .iter()
            .filter(|name| name.starts_with("BookCardIsland_"))
            .count(),
        3
    );

    for fragment in &fragments {
        for component in island_components(fragment) {
            assert!(
                islands::is_swappable_island(&component),
                "{component} would never be released after a swap"
            );
        }
    }
    assert!(!islands::is_swappable_island("SearchBar_0"));
}

#[tokio::test]
async fn a_skip_link_before_the_cards_leads_to_the_pager() {
    let app = TestApp::builder().file_database().build().await;
    seed_books(&app, 5).await;

    for (uri, label) in [
        ("/?per_page=2&lang=en", "Skip to pagination"),
        ("/?per_page=2&lang=fr", "Aller à la pagination"),
        (
            "/fragments/books?per_page=2&page=2&lang=en",
            "Skip to pagination",
        ),
    ] {
        let (status, page) = body_of(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        let skip = page
            .find("class=\"btn btn-primary skip-to-pager\"")
            .unwrap_or_else(|| panic!("{uri}: no skip link"));
        let first_card = page.find("class=\"book-card").unwrap();
        assert!(
            skip < first_card,
            "{uri}: the skip link comes after the cards"
        );
        assert!(
            page[skip..].starts_with(&format!(
                "class=\"btn btn-primary skip-to-pager\">{label}</a>"
            )),
            "{uri}"
        );
        assert!(
            page[..skip].ends_with("<a href=\"#catalog-pager\" "),
            "{uri}"
        );
        assert!(page.contains("<nav id=\"catalog-pager\" aria-label=\"Pagination\" tabindex=\"-1\" class=\"catalog-pager\">"), "{uri}");
    }

    for uri in ["/?lang=en", "/fragments/books?per_page=2&page=9&lang=en"] {
        let (_, page) = body_of(&app, uri).await;
        assert!(
            !page.contains("skip-to-pager"),
            "{uri}: a skip link without a pager"
        );
    }
}
