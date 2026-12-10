mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

async fn get(app: &TestApp, uri: &str) -> (StatusCode, Option<String>, String) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(
                    header::ACCEPT,
                    "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let location = response
        .headers()
        .get(header::LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
    let body = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    (status, location, body)
}

fn switch_href(html: &str) -> String {
    let start = html
        .find("href=\"/set-language?")
        .unwrap_or_else(|| panic!("no language switch in {html}"))
        + 6;
    let end = start + html[start..].find('"').unwrap();
    html[start..end].replace("&amp;", "&")
}

async fn switch_lands_on(app: &TestApp, page: &str) -> String {
    let (status, _, html) = get(app, page).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let (status, location, _) = get(app, &switch_href(&html)).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    location.unwrap()
}

#[tokio::test]
async fn catalog_switch_returns_to_the_same_search_filter_and_page() {
    let app = TestApp::new().await;
    assert_eq!(
        switch_lands_on(
            &app,
            "/?q=harbor+tales&format=epub&sort=title_asc&page=2&lang=en"
        )
        .await,
        "/?q=harbor+tales&format=epub&sort=title_asc&page=2"
    );
}

#[tokio::test]
async fn login_reader_and_portal_offer_a_switch_that_keeps_the_page() {
    let app = TestApp::new().await;
    let file_id = upload_epub(
        &app,
        minimal_epub(
            "Switch Book",
            "Author",
            "<html><body><p>x</p></body></html>",
        ),
    )
    .await;

    assert_eq!(
        switch_lands_on(&app, "/login?next=%2F%3Fq%3Dx%26page%3D2").await,
        "/login?next=/%3Fq%3Dx%26page%3D2"
    );
    let (_, _, login) = get(&app, "/login?next=/%3Fq%3Dx%26page%3D2").await;
    assert!(
        login.contains("name=\"next\" value=\"/?q=x&amp;page=2\""),
        "{login}"
    );

    assert_eq!(
        switch_lands_on(&app, &format!("/reader/{file_id}")).await,
        format!("/reader/{file_id}")
    );
    assert_eq!(switch_lands_on(&app, "/opds/portal").await, "/opds/portal");
    assert_eq!(switch_lands_on(&app, "/kindle?lang=fr").await, "/kindle");
}

#[tokio::test]
async fn language_switch_refuses_off_site_return_targets() {
    let app = TestApp::new().await;
    for target in [
        "//evil.example",
        "https://evil.example/",
        "/%5Cevil.example",
        "%2F%2Fevil.example",
        "/%09/evil.example",
        "evil.example",
    ] {
        let (status, location, _) =
            get(&app, &format!("/set-language?lang=en&return_to={target}")).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{target}");
        assert_eq!(location.as_deref(), Some("/"), "{target}");
    }
}

#[tokio::test]
async fn settings_pages_switch_language_without_losing_their_query() {
    let app = TestApp::new().await;
    assert_eq!(
        switch_lands_on(&app, "/settings/smtp?saved=1").await,
        "/settings/smtp?saved=1"
    );
    assert_eq!(
        switch_lands_on(&app, "/settings/plugins?status=saved&lang=en").await,
        "/settings/plugins?status=saved"
    );
    assert_eq!(
        switch_lands_on(&app, "/settings/devices").await,
        "/settings/devices"
    );
    assert_eq!(switch_lands_on(&app, "/settings").await, "/settings");
}
