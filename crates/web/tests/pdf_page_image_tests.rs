mod support;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;

struct Answer {
    status: StatusCode,
    content_type: String,
    nosniff: bool,
    body: Vec<u8>,
}

impl Answer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

async fn answer(router: &Router, uri: &str) -> Answer {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(header::ACCEPT, "application/json")
                .header(header::COOKIE, "foxing_lang=en")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let header_text = |name| {
        response
            .headers()
            .get(name)
            .map(|value: &header::HeaderValue| value.to_str().unwrap().to_string())
            .unwrap_or_default()
    };
    let content_type = header_text(header::CONTENT_TYPE);
    let nosniff = header_text(header::X_CONTENT_TYPE_OPTIONS) == "nosniff";
    let body = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    Answer {
        status,
        content_type,
        nosniff,
        body,
    }
}

fn two_page_pdf() -> Vec<u8> {
    two_page_pdf_with("", &[])
}

fn two_page_pdf_with(catalog_entries: &str, extra_objects: &[&str]) -> Vec<u8> {
    let page = |text: &str| format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let first = page("First page");
    let second = page("Second page");
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog_entries}>>"),
        "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 7 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{first}\nendstream", first.len()),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources << /Font << /F1 7 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{second}\nendstream", second.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Title (Paged Pdf) /Author (Fixture Author) >>".to_string(),
    ];
    objects.extend(extra_objects.iter().map(|object| object.to_string()));
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R /Info 8 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}

fn pageless_pdf() -> Vec<u8> {
    b"%PDF-1.4\n1 0 obj\n<< /Title (Pageless Pdf) /Author (Fixture Author) >>\nendobj\ntrailer\n<< >>\n%%EOF".to_vec()
}

async fn upload_pdf(app: &TestApp, pdf: &[u8]) -> uuid::Uuid {
    let boundary = "pdf-page-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"paged.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    body.extend_from_slice(pdf);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ACCEPT, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    uuid::Uuid::parse_str(json["file_ids"][0].as_str().unwrap()).unwrap()
}

fn png_width(png: &[u8]) -> u32 {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    u32::from_be_bytes(png[16..20].try_into().unwrap())
}

#[tokio::test]
async fn the_pdf_reader_lists_one_lazy_image_per_page() {
    let app = TestApp::new().await;
    let file_id = upload_pdf(&app, &two_page_pdf()).await;

    let page = answer(&app.router, &format!("/reader/{file_id}")).await;
    let html = page.text();
    assert_eq!(page.status, StatusCode::OK, "{html}");
    assert_eq!(html.matches("class=\"pdf-page\"").count(), 2, "{html}");
    assert!(
        html.contains(&format!("/api/books/{file_id}/pdf-page/1?width=1600 1600w")),
        "{html}"
    );
    assert!(
        html.contains("loading=\"lazy\"") || html.contains("loading=\"eager\""),
        "{html}"
    );
    assert!(html.contains("Page 2 of 2"), "{html}");
    assert!(!html.contains("<iframe"), "{html}");
    assert!(
        html.contains(&format!("href=\"/api/books/{file_id}/stream\"")),
        "{html}"
    );
}

#[tokio::test]
async fn pdf_bookmarks_become_a_contents_drawer_pointing_at_page_anchors() {
    let app = TestApp::new().await;
    let pdf = two_page_pdf_with(
        "/Outlines 9 0 R ",
        &[
            "<< /Type /Outlines /First 10 0 R /Last 11 0 R >>",
            "<< /Title (Opening) /Parent 9 0 R /Next 11 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (Closing) /Parent 9 0 R /Prev 10 0 R /Dest [5 0 R /Fit] >>",
        ],
    );
    let file_id = upload_pdf(&app, &pdf).await;

    let html = answer(&app.router, &format!("/reader/{file_id}"))
        .await
        .text();

    assert!(html.contains("data-component=\"PdfOutline"), "{html}");
    assert!(html.contains(">Opening</button>"), "{html}");
    assert!(html.contains(">Closing</button>"), "{html}");
    assert!(html.contains("id=\"pdf-page-2\""), "{html}");
}

#[tokio::test]
async fn a_pdf_without_bookmarks_has_no_contents_button() {
    let app = TestApp::new().await;
    let file_id = upload_pdf(&app, &two_page_pdf()).await;

    let html = answer(&app.router, &format!("/reader/{file_id}"))
        .await
        .text();

    assert!(!html.contains("contents-btn"), "{html}");
}

#[tokio::test]
async fn a_pdf_page_is_served_as_a_png_of_the_requested_width() {
    let app = TestApp::new().await;
    let file_id = upload_pdf(&app, &two_page_pdf()).await;

    for width in [480, 800] {
        let image = answer(
            &app.router,
            &format!("/api/books/{file_id}/pdf-page/1?width={width}"),
        )
        .await;
        assert_eq!(image.status, StatusCode::OK, "{}", image.text());
        assert_eq!(image.content_type, "image/png");
        assert!(image.nosniff);
        assert_eq!(png_width(&image.body), width);
    }
}

#[tokio::test]
async fn pdf_page_requests_outside_the_document_or_the_allowed_widths_are_refused() {
    let app = TestApp::new().await;
    let file_id = upload_pdf(&app, &two_page_pdf()).await;

    let odd_width = answer(
        &app.router,
        &format!("/api/books/{file_id}/pdf-page/0?width=500"),
    )
    .await;
    assert!(odd_width.status.is_client_error(), "{}", odd_width.status);

    let missing_page = answer(
        &app.router,
        &format!("/api/books/{file_id}/pdf-page/2?width=480"),
    )
    .await;
    assert_eq!(missing_page.status, StatusCode::NOT_FOUND);

    let epub_id = upload_epub(
        &app,
        minimal_epub("Paged Epub", "Fixture Author", "<p>one</p>"),
    )
    .await;
    let epub_page = answer(
        &app.router,
        &format!("/api/books/{epub_id}/pdf-page/0?width=480"),
    )
    .await;
    assert!(epub_page.status.is_client_error(), "{}", epub_page.status);

    let anonymous = answer(
        &app.anonymous_router,
        &format!("/api/books/{file_id}/pdf-page/0?width=480"),
    )
    .await;
    assert_ne!(anonymous.status, StatusCode::OK);
    assert_ne!(anonymous.content_type, "image/png");
}

#[tokio::test]
async fn a_pdf_without_pages_keeps_the_embedded_viewer() {
    let app = TestApp::new().await;
    let file_id = upload_pdf(&app, &pageless_pdf()).await;

    let page = answer(&app.router, &format!("/reader/{file_id}")).await;
    let html = page.text();
    assert_eq!(page.status, StatusCode::OK, "{html}");
    assert!(html.contains("<iframe"), "{html}");
    assert!(!html.contains("class=\"pdf-page\""), "{html}");
}
