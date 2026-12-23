mod support;

use axum::http::StatusCode;
use domain::Book;
use support::TestApp;
use web::components::catalog_nav::{CatalogScope, CATALOG_PAGE_SIZE};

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

#[tokio::test]
async fn fragment_returns_server_rendered_page_with_pager() {
    let app = TestApp::builder().language("fr").build().await;
    seed_books(&app, CATALOG_PAGE_SIZE + 2).await;

    let (status, first) = app.get_text("/fragments/books?sort=title_asc").await;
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
        let (_, second) = app.get_text(&second_page).await;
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

    let (_, index) = app.get_text("/").await;
    assert_eq!(
        index.matches("class=\"book-card").count(),
        CATALOG_PAGE_SIZE as usize
    );
    assert!(index.contains("class=\"catalog-pager\""));

    let (_, empty) = app.get_text("/fragments/books?q=introuvable").await;
    assert!(empty.contains("empty-state"));
    assert!(empty.contains("introuvable"));
    assert!(!empty.contains("catalog-pager"));

    let (status, _) = app.get_text("/fragments/books?page=0").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn catalog_urls_encode_utf8_bytes() {
    let scope = |query: Option<&str>, format: Option<&str>, sort: Option<&str>| CatalogScope {
        query: query.map(str::to_string),
        format: format.map(str::to_string),
        sort: sort.map(str::to_string),
        ..CatalogScope::default()
    };
    assert_eq!(
        scope(Some("été"), None, None).url("/", 1),
        "/?q=%C3%A9t%C3%A9"
    );
    assert_eq!(
        scope(Some("a b"), Some("pdf"), Some("title_asc")).url("/", 3),
        "/?q=a+b&format=pdf&sort=title_asc&page=3"
    );
    assert_eq!(scope(None, Some("all"), Some("recent")).url("/", 1), "/");
    assert_eq!(
        islands::filter_url(&[("sort", "series"), ("series", "Dune & co")]),
        "/?sort=series&series=Dune+%26+co"
    );
    assert_eq!(islands::filter_url(&[("tag", "SF")]), "/?tag=SF");
}

#[tokio::test]
async fn pager_links_keep_a_custom_page_size() {
    let app = TestApp::new().await;
    seed_books(&app, 9).await;

    let (_, page) = app.get_text("/?per_page=3&page=2&lang=en").await;
    assert!(page.contains("Page 2 of 3"), "{page}");
    assert_eq!(pager_link(&page, "prev"), "/?per_page=3");
    let next = pager_link(&page, "next");
    assert!(
        next.starts_with("/?page=3&after=") && next.ends_with("&per_page=3"),
        "{next}"
    );

    let (_, default_size) = app
        .get_text(&format!("/fragments/books?per_page={CATALOG_PAGE_SIZE}"))
        .await;
    assert!(!default_size.contains("per_page="));
}

#[tokio::test]
async fn page_past_the_end_says_so_and_links_back_to_the_last_page() {
    let app = TestApp::new().await;
    seed_books(&app, 9).await;

    let (status, past) = app
        .get_text("/fragments/books?per_page=3&page=7&lang=en")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(past.contains("No books on this page"), "{past}");
    assert!(past.contains("href=\"/?page=3&amp;per_page=3\""), "{past}");
    assert!(!past.contains("Your library is empty"));
    assert!(!past.contains("catalog-pager"));

    let (_, french) = app.get_text("/fragments/books?page=2&lang=fr").await;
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
        let (status, fragment) = app.get_text(uri).await;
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
        let (status, page) = app.get_text(uri).await;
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
        let (_, page) = app.get_text(uri).await;
        assert!(
            !page.contains("skip-to-pager"),
            "{uri}: a skip link without a pager"
        );
    }
}

#[tokio::test]
async fn submitting_the_search_form_keeps_the_sort_and_filters() {
    let app = TestApp::new().await;
    seed_books(&app, 1).await;

    let (_, html) = app
        .get_text("/?q=old&format=epub&sort=title_asc&tag=a%26b&page=1")
        .await;
    let start = html.find("class=\"search-form\"").unwrap();
    let form = &html[start..start + html[start..].find("</form>").unwrap()];
    for (name, value) in [
        ("format", "epub"),
        ("sort", "title_asc"),
        ("tag", "a&amp;b"),
    ] {
        assert!(
            form.contains(&format!(
                "<input type=\"hidden\" name=\"{name}\" value=\"{value}\""
            )),
            "{name}: {form}"
        );
    }
    assert_eq!(form.matches("type=\"hidden\"").count(), 3, "{form}");
}
