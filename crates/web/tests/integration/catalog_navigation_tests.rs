use crate::support::{minimal_epub, TestApp};
use application::BookMetadataEdit;
use axum::http::StatusCode;

async fn upload(app: &TestApp, title: &str, author: &str) -> uuid::Uuid {
    let file_id = crate::support::upload_epub(
        app,
        minimal_epub(title, author, "<html><body><p>x</p></body></html>"),
    )
    .await;
    app.book_id_of(file_id).await
}

async fn edit(
    app: &TestApp,
    book_id: uuid::Uuid,
    title: &str,
    authors: &str,
    discworld_number: Option<&str>,
) {
    app.state
        .update_book_metadata_use_case
        .execute(
            book_id,
            BookMetadataEdit {
                title: title.to_string(),
                authors: authors.to_string(),
                series: discworld_number.map(|_| "Discworld".to_string()),
                series_index: discworld_number.map(str::to_string),
                ..BookMetadataEdit::default()
            },
        )
        .await
        .expect("metadata edit");
}

fn hrefs_with_prefix<'a>(feed: &'a str, prefix: &str) -> Vec<&'a str> {
    feed.match_indices(&format!("href=\"{prefix}"))
        .map(|(start, _)| {
            let value = &feed[start + "href=\"".len()..];
            &value[..value.find('"').unwrap()]
        })
        .collect()
}

#[tokio::test]
async fn authors_and_series_have_catalog_filters_and_opds_navigation_feeds() {
    let app = TestApp::builder()
        .language("fr")
        .file_database()
        .build()
        .await;
    let mort = upload(&app, "Mort", "Terry Pratchett").await;
    let omens = upload(&app, "Good Omens", "Terry Pratchett").await;
    let sourcery = upload(&app, "Sourcery", "Terry Pratchett").await;
    upload(&app, "Coraline", "Neil Gaiman").await;
    edit(&app, mort, "Mort", "Terry Pratchett", Some("4")).await;
    edit(&app, sourcery, "Sourcery", "Terry Pratchett", Some("5")).await;
    edit(
        &app,
        omens,
        "Good Omens",
        "Terry Pratchett & Neil Gaiman",
        None,
    )
    .await;

    let (status, by_author) = app.get_text("/?author=Neil%20Gaiman").await;
    assert_eq!(status, StatusCode::OK);
    assert!(by_author.contains("Coraline") && by_author.contains("Good Omens"));
    assert!(!by_author.contains("Sourcery"));
    assert!(by_author.contains("Auteur : Neil Gaiman"), "{by_author}");
    assert!(
        by_author.contains("href=\"/?author=Neil+Gaiman\""),
        "{by_author}"
    );

    let (status, root) = app.get_text("/opds?format=xml").await;
    assert_eq!(status, StatusCode::OK);
    assert!(root.contains("href=\"/opds/authors\"") && root.contains("href=\"/opds/series\""));

    let (status, authors) = app.get_text("/opds/authors").await;
    assert_eq!(status, StatusCode::OK);
    let gaiman = authors.find("<title>Neil Gaiman</title>").expect(&authors);
    let pratchett = authors
        .find("<title>Terry Pratchett</title>")
        .expect(&authors);
    assert!(gaiman < pratchett, "authors follow their sort names");
    assert!(authors.contains("Livres : 3"), "{authors}");
    let author_feeds = hrefs_with_prefix(&authors, "/opds/authors/");
    assert_eq!(author_feeds.len(), 2);
    let (status, gaiman_books) = app.get_text(author_feeds[0]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(gaiman_books.contains("Coraline") && gaiman_books.contains("Good Omens"));
    assert!(!gaiman_books.contains("Mort"));

    let (_, series) = app.get_text("/opds/series").await;
    let series_feeds = hrefs_with_prefix(&series, "/opds/series/");
    assert_eq!(series_feeds.len(), 1, "{series}");
    let (_, discworld) = app.get_text(series_feeds[0]).await;
    let first = discworld.find("<title>Mort</title>").expect(&discworld);
    let second = discworld.find("<title>Sourcery</title>").expect(&discworld);
    assert!(first < second, "a series feed follows the series numbers");

    for missing in [
        format!("/opds/authors/{}", uuid::Uuid::new_v4()),
        format!("/opds/series/{}", uuid::Uuid::new_v4()),
        "/opds/authors?page=2".to_string(),
    ] {
        assert_eq!(
            app.get_text(&missing).await.0,
            StatusCode::NOT_FOUND,
            "{missing}"
        );
    }
    assert_eq!(
        app.get_text("/opds/series?page=0").await.0,
        StatusCode::BAD_REQUEST
    );
}
