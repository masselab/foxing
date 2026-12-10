mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

#[tokio::test]
async fn every_catalog_dialog_is_named_by_its_heading() {
    let app = TestApp::new().await;
    upload_epub(
        &app,
        minimal_epub(
            "Dialog Fixture",
            "Dialog Author",
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>Chapter</p></body></html>",
        ),
    )
    .await;
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let html = String::from_utf8(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();

    let dialogs: Vec<&str> = html
        .match_indices("<dialog")
        .map(|(index, _)| &html[index..index + html[index..].find('>').unwrap()])
        .collect();
    assert!(dialogs.len() >= 3, "{dialogs:?}");
    for dialog in dialogs {
        let labelled_by = dialog
            .split("aria-labelledby=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_else(|| panic!("dialog without aria-labelledby: {dialog}"));
        assert!(
            html.contains(&format!("id=\"{labelled_by}\"")),
            "missing heading #{labelled_by}"
        );
    }
}
