mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::routes::file_response::{content_disposition, parse_range, Disposition, RangeRequest};

fn request(uri: &str, range: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().uri(uri);
    if let Some(range) = range {
        builder = builder.header("Range", range);
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn downloads_advertise_and_serve_byte_ranges() {
    let app = TestApp::new().await;
    let epub = minimal_epub(
        "Ranged Book",
        "Range Author",
        "<html><body><p>x</p></body></html>",
    );
    let file_id = upload_epub(&app, epub.clone()).await;
    let uri = format!("/api/books/{file_id}/download");

    let full = app
        .router
        .clone()
        .oneshot(request(&uri, None))
        .await
        .unwrap();
    assert_eq!(full.status(), StatusCode::OK);
    assert_eq!(full.headers().get("accept-ranges").unwrap(), "bytes");
    assert_eq!(
        full.headers().get("content-length").unwrap(),
        epub.len().to_string().as_str()
    );
    let disposition = full
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        disposition.starts_with("attachment; filename=\"Ranged Book.epub\""),
        "{disposition}"
    );
    assert_eq!(
        full.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .as_ref(),
        epub.as_slice()
    );

    let partial = app
        .router
        .clone()
        .oneshot(request(&uri, Some("bytes=10-19")))
        .await
        .unwrap();
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        partial.headers().get("content-range").unwrap(),
        format!("bytes 10-19/{}", epub.len()).as_str()
    );
    assert_eq!(
        partial
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .as_ref(),
        &epub[10..20]
    );

    let suffix = app
        .router
        .clone()
        .oneshot(request(&uri, Some("bytes=-5")))
        .await
        .unwrap();
    assert_eq!(suffix.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        suffix
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .as_ref(),
        &epub[epub.len() - 5..]
    );

    let beyond = app
        .router
        .clone()
        .oneshot(request(&uri, Some(&format!("bytes={}-", epub.len()))))
        .await
        .unwrap();
    assert_eq!(beyond.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        beyond.headers().get("content-range").unwrap(),
        format!("bytes */{}", epub.len()).as_str()
    );

    let stream = app
        .router
        .clone()
        .oneshot(request(
            &format!("/api/books/{file_id}/stream"),
            Some("bytes=0-3"),
        ))
        .await
        .unwrap();
    assert_eq!(stream.status(), StatusCode::PARTIAL_CONTENT);
    assert!(stream
        .headers()
        .get("content-disposition")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("inline"));
}

#[test]
fn range_parser_covers_edge_cases() {
    assert_eq!(parse_range(None, 100), RangeRequest::Full);
    assert_eq!(parse_range(Some("items=0-1"), 100), RangeRequest::Full);
    assert_eq!(parse_range(Some("bytes=0-1,5-6"), 100), RangeRequest::Full);
    assert_eq!(
        parse_range(Some("bytes=90-500"), 100),
        RangeRequest::Partial {
            start: 90,
            end_inclusive: 99
        }
    );
    assert_eq!(
        parse_range(Some("bytes=-500"), 100),
        RangeRequest::Partial {
            start: 0,
            end_inclusive: 99
        }
    );
    assert_eq!(
        parse_range(Some("bytes=5-2"), 100),
        RangeRequest::Unsatisfiable
    );
    assert_eq!(
        parse_range(Some("bytes=-0"), 100),
        RangeRequest::Unsatisfiable
    );
    assert_eq!(
        parse_range(Some("bytes=abc"), 100),
        RangeRequest::Unsatisfiable
    );
}

#[test]
fn content_disposition_neutralises_header_injection_and_keeps_unicode() {
    let value = content_disposition(
        Disposition::Attachment,
        "Évasion \"x\"\r\nSet-Cookie: a.epub",
    )
    .unwrap();
    let text = value.to_str().unwrap();
    assert!(!text.contains('\r') && !text.contains('\n'));
    assert!(
        text.contains("filename=\"_vasion _x___Set-Cookie: a.epub\""),
        "{text}"
    );
    assert!(
        text.contains("filename*=UTF-8''%C3%89vasion%20%22x%22%0D%0ASet-Cookie%3A%20a.epub"),
        "{text}"
    );
}

async fn body_of(response: axum::response::Response) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

#[tokio::test]
async fn download_length_comes_from_the_stored_file_not_the_recorded_size() {
    let app = TestApp::new().await;
    let epub = minimal_epub(
        "Length Book",
        "Length Author",
        "<html><body><p>len</p></body></html>",
    );
    let file_id = upload_epub(&app, epub.clone()).await;
    let uri = format!("/api/books/{file_id}/download");
    let on_disk = epub.len();

    for recorded_size in [7_i64, (on_disk * 3) as i64] {
        let updated = sqlx::query("UPDATE book_files SET size_bytes = ? WHERE id = ?")
            .bind(recorded_size)
            .bind(file_id.to_string())
            .execute(&app.pool)
            .await
            .unwrap();
        assert_eq!(updated.rows_affected(), 1);

        let full = app
            .router
            .clone()
            .oneshot(request(&uri, None))
            .await
            .unwrap();
        assert_eq!(full.status(), StatusCode::OK);
        assert_eq!(
            full.headers().get("content-length").unwrap(),
            on_disk.to_string().as_str(),
            "recorded size {recorded_size}"
        );
        assert_eq!(body_of(full).await, epub);

        let suffix = app
            .router
            .clone()
            .oneshot(request(&uri, Some("bytes=-10")))
            .await
            .unwrap();
        assert_eq!(suffix.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            suffix.headers().get("content-range").unwrap(),
            format!("bytes {}-{}/{on_disk}", on_disk - 10, on_disk - 1).as_str()
        );
        assert_eq!(body_of(suffix).await, epub[on_disk - 10..]);

        let beyond_file = app
            .router
            .clone()
            .oneshot(request(&uri, Some(&format!("bytes={on_disk}-"))))
            .await
            .unwrap();
        assert_eq!(beyond_file.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            beyond_file.headers().get("content-range").unwrap(),
            format!("bytes */{on_disk}").as_str()
        );
    }
}
