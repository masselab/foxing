use crate::support::hostile_packages::{
    attribute_entity_epub, container_doctype_epub, described_epub, external_doctype_epub,
    namespace_epub, parameter_entity_epub, single_byte_package_epub, text_entity_epub,
    utf16_package_epub,
};
use crate::support::reader_fixtures::{
    epub3_with_cover_image, epub_with_cover, epub_with_extra, epub_with_large_package,
    epub_with_large_toc, epub_with_lying_package, epub_with_package_body, epub_with_spine_document,
    granted_prefix, oversized_document, replace_stored_book, PACKAGE_CAP_EXCEEDED, SMALL_CHAPTER,
};
use crate::support::{upload_epub, TestApp};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use domain::MAX_READER_DOCUMENT_BYTES;
use http_body_util::BodyExt;
use std::time::Duration;
use tower::ServiceExt;
use web::reader_limits::{ReaderClient, ReaderQuotas};
use zip::CompressionMethod;

const IDLE_RESOURCE_REQUESTS: usize = 6;
const DOWNLOAD_DEADLINE: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(15)
} else {
    Duration::from_secs(3)
};

async fn send(app: &TestApp, uri: &str) -> Response {
    app.router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body_of(response: Response) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

async fn upload_response(app: &TestApp, epub: Vec<u8>) -> Response {
    let boundary = "oversized-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn uploading_an_epub_with_a_document_above_the_reader_cap_is_refused_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let oversized = vec![b'x'; 17 * 1024 * 1024];
    let response = upload_response(
        &app,
        epub_with_extra(&[("OEBPS/big.xhtml", CompressionMethod::Deflated, &oversized)]),
    )
    .await;

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let message = String::from_utf8(body_of(response).await).unwrap();
    assert!(
        message.contains("OEBPS/big.xhtml") && message.contains("16 MiB"),
        "{message}"
    );
    let listed = send(&app, "/api/books").await;
    assert_eq!(body_of(listed).await, b"[]");

    let at_cap = vec![b'y'; MAX_READER_DOCUMENT_BYTES as usize];
    let accepted = upload_response(
        &app,
        epub_with_extra(&[("OEBPS/big.xhtml", CompressionMethod::Deflated, &at_cap)]),
    )
    .await;
    assert_eq!(accepted.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn upload_finds_reader_documents_by_media_type_and_spine_not_by_extension() {
    let app = TestApp::builder().file_database().build().await;
    let oversized = oversized_document();
    for (href, media_type) in [
        ("big.xml", "application/xhtml+xml"),
        ("big.dat", "application/octet-stream"),
    ] {
        let response =
            upload_response(&app, epub_with_spine_document(href, media_type, &oversized)).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{href}"
        );
        let message = String::from_utf8(body_of(response).await).unwrap();
        assert!(
            message.contains(&format!("OEBPS/{href}")) && message.contains("16 MiB"),
            "{message}"
        );
    }
    let listed = send(&app, "/api/books").await;
    assert_eq!(body_of(listed).await, b"[]");

    let media_outside_the_spine = upload_response(
        &app,
        epub_with_extra(&[("OEBPS/big.bin", CompressionMethod::Deflated, &oversized)]),
    )
    .await;
    assert_eq!(media_outside_the_spine.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn oversized_documents_already_in_the_library_are_refused_with_413_on_both_reader_routes() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[(
            "OEBPS/big.xhtml",
            CompressionMethod::Deflated,
            b"<p>small</p>",
        )]),
    )
    .await;
    let oversized = vec![b'x'; MAX_READER_DOCUMENT_BYTES as usize + 1];
    replace_stored_book(
        &app,
        file_id,
        &epub_with_extra(&[("OEBPS/big.xhtml", CompressionMethod::Deflated, &oversized)]),
    )
    .await;
    let granted = format!("{}big.xhtml", granted_prefix(&app, file_id).await);
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/big.xhtml");

    for uri in [granted.as_str(), authenticated.as_str()] {
        let response = send(&app, uri).await;
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE, "{uri}");
        let message = String::from_utf8(body_of(response).await).unwrap();
        assert!(message.contains("16 MiB"), "{message}");
    }
    let chapter = send(
        &app,
        &format!("/api/books/{file_id}/content/OEBPS/ch1.xhtml"),
    )
    .await;
    assert_eq!(chapter.status(), StatusCode::OK);
}

#[test]
fn idle_resource_responses_leave_downloads_responsive() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), async {
            let media: Vec<u8> = (0..2 * 1024 * 1024u32)
                .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect();
            let app = TestApp::new().await;
            let epub = epub_with_extra(&[
                ("OEBPS/stored.bin", CompressionMethod::Stored, &media),
                ("OEBPS/deflated.bin", CompressionMethod::Deflated, &media),
            ]);
            let file_id = upload_epub(&app, epub.clone()).await;

            let mut idle = Vec::new();
            for entry in ["stored.bin", "deflated.bin"] {
                for _ in 0..IDLE_RESOURCE_REQUESTS {
                    let response =
                        send(&app, &format!("/api/books/{file_id}/content/OEBPS/{entry}")).await;
                    assert_eq!(response.status(), StatusCode::OK);
                    idle.push(response);
                }
            }

            let download = tokio::time::timeout(DOWNLOAD_DEADLINE, async {
                let response = send(&app, &format!("/api/books/{file_id}/download")).await;
                assert_eq!(response.status(), StatusCode::OK);
                body_of(response).await
            })
            .await
            .expect("a download stalled behind idle reader responses");
            assert_eq!(download, epub);

            for response in idle {
                assert_eq!(body_of(response).await, media);
            }
        })
        .await
        .expect("idle reader responses blocked the server");
    });
}

#[tokio::test]
async fn chapters_reserve_their_render_budget_before_reading_and_redirects_never_read() {
    let app = TestApp::builder()
        .file_database()
        .reader_quotas(ReaderQuotas {
            archive: infrastructure::reader::ReaderLimits {
                queue_timeout: Duration::from_millis(200),
                ..ReaderQuotas::DEFAULT.archive
            },
            ..ReaderQuotas::DEFAULT
        })
        .build()
        .await;
    let file_id = upload_epub(&app, epub_with_extra(&[])).await;
    replace_stored_book(
        &app,
        file_id,
        &epub_with_extra(&[(
            "OEBPS/ch1.xhtml",
            CompressionMethod::Deflated,
            &[0xff, 0xfe, 0xfd],
        )]),
    )
    .await;

    let redirect = send(&app, &format!("/api/books/{file_id}/chapter-html/0")).await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);

    let mut whole_budget = Vec::new();
    for owner in 0..4u128 {
        let client = ReaderClient::Account(uuid::Uuid::from_u128(owner));
        whole_budget.push(
            app.state
                .reader_gates
                .documents
                .reserve(&client, u64::MAX)
                .await
                .unwrap(),
        );
    }
    let chapter = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(chapter.status(), StatusCode::SERVICE_UNAVAILABLE);

    drop(whole_budget);
    let chapter = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(chapter.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

fn chapter_filled_with(filler: u8, filler_bytes: usize) -> Vec<u8> {
    let mut chapter = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>"#.to_vec();
    chapter.resize(chapter.len() + filler_bytes, filler);
    chapter.extend_from_slice(b"</p></body></html>");
    chapter
}

#[tokio::test]
async fn chapter_json_stays_within_the_render_reservation_whatever_the_chapter_holds() {
    let app = TestApp::builder().file_database().build().await;
    for filler in [0x01u8, b'"', b'\\'] {
        let chapter = chapter_filled_with(filler, 15 * 1024 * 1024);
        let file_id = upload_epub(
            &app,
            epub_with_extra(&[("OEBPS/ch1.xhtml", CompressionMethod::Deflated, &chapter)]),
        )
        .await;
        let declared = chapter.len();
        drop(chapter);

        let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let json = body_of(response).await;
        assert!(
            json.len() <= 2 * declared + 1024,
            "filler {filler:#x}: {} bytes of JSON for a {declared} byte chapter reserved at 3 copies",
            json.len()
        );
        let parsed: serde_json::Value = serde_json::from_slice(&json).unwrap();
        let html = parsed["html_content"].as_str().unwrap();
        assert!(html
            .chars()
            .all(|c| c >= ' ' || matches!(c, '\t' | '\n' | '\r')));
        assert!(html.ends_with("</p></body></html>"));
    }
}

#[tokio::test]
async fn upload_refuses_package_files_above_the_package_cap_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let response = upload_response(&app, epub_with_large_package(PACKAGE_CAP_EXCEEDED)).await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let message = String::from_utf8(body_of(response).await).unwrap();
    assert!(
        message.contains("OEBPS/content.opf") && message.contains("4 MiB"),
        "{message}"
    );
    let lying = upload_response(&app, epub_with_lying_package()).await;
    assert!(lying.status().is_client_error(), "{}", lying.status());
    let listed = send(&app, "/api/books").await;
    assert_eq!(body_of(listed).await, b"[]");

    let within_cap = upload_response(&app, epub_with_large_package(1024 * 1024)).await;
    assert_eq!(within_cap.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn a_book_whose_unread_ncx_is_above_the_package_cap_uploads_and_reads() {
    let app = TestApp::builder().file_database().build().await;

    let file_id = upload_epub(&app, epub_with_large_toc(PACKAGE_CAP_EXCEEDED)).await;

    let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value = serde_json::from_slice(&body_of(response).await).unwrap();
    assert!(
        chapter["html_content"].as_str().unwrap().contains("small"),
        "{chapter}"
    );
}

#[tokio::test]
async fn both_reader_routes_refuse_a_stored_book_whose_package_is_above_the_cap() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, epub_with_extra(&[])).await;
    replace_stored_book(
        &app,
        file_id,
        &epub_with_large_package(PACKAGE_CAP_EXCEEDED),
    )
    .await;

    for route in ["chapter", "chapter-html"] {
        let response = send(&app, &format!("/api/books/{file_id}/{route}/0")).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{route}"
        );
        let message = String::from_utf8(body_of(response).await).unwrap();
        assert!(
            message.contains("OEBPS/content.opf") && message.contains("4 MiB"),
            "{route}: {message}"
        );
    }
}

fn files_named(root: &std::path::Path, file_name: &str) -> usize {
    let mut found = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(file_name))
            {
                found += 1;
            }
        }
    }
    found
}

#[tokio::test]
async fn upload_keeps_a_book_whose_cover_is_above_the_cover_cap_without_its_cover() {
    let app = TestApp::builder().file_database().build().await;
    let oversized_cover: Vec<u8> = (0..25 * 1024 * 1024)
        .map(|index: usize| (index % 251) as u8)
        .collect();

    let response = upload_response(&app, epub_with_cover(&oversized_cover)).await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let book: serde_json::Value = serde_json::from_slice(&body_of(response).await).unwrap();
    assert!(book["cover_path"].is_null(), "{book}");
    assert_eq!(files_named(app.dir.path(), "cover"), 0);

    let within_cap = upload_response(&app, epub_with_cover(&oversized_cover[..1024 * 1024])).await;
    assert_eq!(within_cap.status(), StatusCode::CREATED);
    let book: serde_json::Value = serde_json::from_slice(&body_of(within_cap).await).unwrap();
    assert!(book["cover_path"].is_string(), "{book}");
    assert_eq!(files_named(app.dir.path(), "cover"), 1);
}

const PROBE_MANIFEST: &str = r#"<manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest>"#;

async fn assert_upload_refused(app: &TestApp, package_body: &str, expected: &str) {
    let response = upload_response(app, epub_with_package_body(package_body)).await;
    assert_eq!(
        response.status(),
        StatusCode::UNPROCESSABLE_ENTITY,
        "{expected}"
    );
    let message = String::from_utf8(body_of(response).await).unwrap();
    assert!(message.contains(expected), "{message}");
    let listed = send(app, "/api/books").await;
    assert_eq!(body_of(listed).await, b"[]");
}

#[tokio::test]
async fn upload_refuses_a_package_with_two_spines_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let package_body = format!(
        r#"{PROBE_MANIFEST}<spine toc="ncx"><itemref idref="ch1"/></spine><spine></spine>"#
    );
    assert_upload_refused(&app, &package_body, "more than one <spine>").await;
}

#[tokio::test]
async fn upload_refuses_a_package_with_malformed_xml_in_its_spine_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let package_body = format!(
        r#"{PROBE_MANIFEST}<spine><itemref idref="ch1"/><itemref idref="ncx" linear="no&"/></spine>"#
    );
    assert_upload_refused(
        &app,
        &package_body,
        "'OEBPS/content.opf' is not well-formed XML",
    )
    .await;
}

async fn assert_epub_refused(app: &TestApp, epub: Vec<u8>, expected: &str) {
    let response = upload_response(app, epub).await;
    assert_eq!(
        response.status(),
        StatusCode::UNPROCESSABLE_ENTITY,
        "{expected}"
    );
    let message = String::from_utf8(body_of(response).await).unwrap();
    assert!(message.contains(expected), "{message}");
    let listed = send(app, "/api/books").await;
    assert_eq!(body_of(listed).await, b"[]");
}

#[tokio::test]
async fn upload_refuses_package_files_whose_doctype_has_an_internal_subset_with_422() {
    let app = TestApp::builder().file_database().build().await;
    assert_epub_refused(
        &app,
        text_entity_epub(16 * 1024, 64),
        "'OEBPS/content.opf' declares a DOCTYPE with an internal subset",
    )
    .await;
    assert_epub_refused(
        &app,
        attribute_entity_epub(16 * 1024, 64, 2),
        "'OEBPS/content.opf' declares a DOCTYPE with an internal subset",
    )
    .await;
    assert_epub_refused(
        &app,
        container_doctype_epub(),
        "'META-INF/container.xml' declares a DOCTYPE with an internal subset",
    )
    .await;
}

#[tokio::test]
async fn packages_whose_doctype_has_only_an_external_id_upload_and_read() {
    let app = TestApp::builder().file_database().build().await;
    let doctypes = [
        r#"<!DOCTYPE package PUBLIC "+//ISBN 0-9673008-1-9//DTD OEB 1.2 Package//EN" "http://openebook.org/dtds/oeb-1.2/oebpkg12.dtd">"#,
        r#"<!DOCTYPE package SYSTEM "http://127.0.0.1:9/never-fetched.dtd">"#,
        r#"<!DOCTYPE package SYSTEM "/nonexistent/never-opened[1].dtd">"#,
    ];
    for doctype in doctypes {
        let file_id = upload_epub(&app, external_doctype_epub(doctype)).await;
        let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
        assert_eq!(response.status(), StatusCode::OK, "{doctype}");
    }
}

#[tokio::test]
async fn html_character_entities_in_a_package_upload_and_read_with_their_characters() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        described_epub(
            "Caf&eacute;&nbsp;&copy;&mdash;Tales",
            "Une &laquo;histoire&raquo;&hellip; &copy; 2024&nbsp;&mdash; fin",
        ),
    )
    .await;

    let listed: serde_json::Value =
        serde_json::from_slice(&body_of(send(&app, "/api/books").await).await).unwrap();
    assert_eq!(listed[0]["title"], "Caf\u{e9}\u{a0}\u{a9}\u{2014}Tales");
    assert_eq!(
        listed[0]["description"],
        "Une \u{ab}histoire\u{bb}\u{2026} \u{a9} 2024 \u{2014} fin"
    );
    let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(response.status(), StatusCode::OK);

    let empty_library = TestApp::builder().file_database().build().await;
    assert_epub_refused(
        &empty_library,
        described_epub("Unknown", "A &notanentity; B"),
        "is not well-formed XML",
    )
    .await;
}

#[tokio::test]
async fn latin1_and_windows_1252_package_documents_upload_with_their_accented_titles() {
    let app = TestApp::builder().file_database().build().await;
    let cases = [
        ("ISO-8859-1", "Caf\u{e9} No\u{eb}l"),
        ("windows-1252", "L\u{2019}\u{153}uvre \u{e0} 5\u{20ac}"),
    ];
    for (encoding, title) in cases {
        let file_id = upload_epub(&app, single_byte_package_epub(encoding, title)).await;
        let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
        assert_eq!(response.status(), StatusCode::OK, "{encoding}");
    }
    let listed: serde_json::Value =
        serde_json::from_slice(&body_of(send(&app, "/api/books").await).await).unwrap();
    let mut titles: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|book| book["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    assert_eq!(
        titles,
        vec![
            "Caf\u{e9} No\u{eb}l",
            "L\u{2019}\u{153}uvre \u{e0} 5\u{20ac}"
        ]
    );
}

#[tokio::test]
async fn a_utf16_package_document_uploads_and_reads() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, utf16_package_epub("Utf16 \u{e9}dition")).await;

    let listed = String::from_utf8(body_of(send(&app, "/api/books").await).await).unwrap();
    assert!(listed.contains("Utf16 \u{e9}dition"), "{listed}");
    let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn upload_refuses_a_package_with_more_than_32_namespaces_in_scope_with_422() {
    let app = TestApp::builder().file_database().build().await;
    assert_epub_refused(
        &app,
        namespace_epub(200, 2_000),
        "more than 32 XML namespaces in scope",
    )
    .await;

    let within_limit = upload_response(&app, namespace_epub(20, 2_000)).await;
    assert_eq!(within_limit.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn both_reader_routes_refuse_a_stored_book_whose_doctype_has_an_internal_subset() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, epub_with_extra(&[])).await;
    replace_stored_book(&app, file_id, &text_entity_epub(16 * 1024, 64)).await;

    for route in ["chapter", "chapter-html"] {
        let response = send(&app, &format!("/api/books/{file_id}/{route}/0")).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{route}"
        );
        let message = String::from_utf8(body_of(response).await).unwrap();
        assert!(
            message.contains("declares a DOCTYPE with an internal subset"),
            "{route}: {message}"
        );
    }
}

#[tokio::test]
async fn upload_refuses_a_deeply_nested_package_with_422() {
    let app = TestApp::builder().file_database().build().await;
    let nested = format!("{}{}", "<a>".repeat(10_000), "</a>".repeat(10_000));
    let package_body = format!(r#"{PROBE_MANIFEST}<spine><itemref idref="ch1"/></spine>{nested}"#);
    assert_upload_refused(&app, &package_body, "nests elements deeper than").await;
}

#[tokio::test]
async fn upload_reads_an_epub3_cover_image_and_its_creators() {
    let app = TestApp::builder().file_database().build().await;
    let cover = b"\x89PNG\r\n\x1a\nepub3-upload-cover";

    let response = upload_response(&app, epub3_with_cover_image(cover)).await;

    assert_eq!(response.status(), StatusCode::CREATED);
    let book: serde_json::Value = serde_json::from_slice(&body_of(response).await).unwrap();
    assert_eq!(book["title"], "Cover Three", "{book}");
    assert_eq!(
        book["contributors"][0]["author"]["name"], "First Author",
        "{book}"
    );
    assert!(
        book["cover_path"]
            .as_str()
            .is_some_and(|path| path.ends_with(".png")),
        "{book}"
    );
    let served = body_of(
        send(
            &app,
            &format!("/api/covers/{}", book["id"].as_str().unwrap()),
        )
        .await,
    )
    .await;
    assert_eq!(served, cover);
}

fn three_chapter_epub(first_chapter: &[u8]) -> Vec<u8> {
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Three Chapters</dc:title><dc:creator>Chapter Author</dc:creator><dc:identifier id="id">three</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="ch2" href="ch2.xhtml" media-type="application/xhtml+xml"/><item id="ch3" href="ch3.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/><itemref idref="ch2"/><itemref idref="ch3"/></spine></package>"#;
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        (
            "OEBPS/ch1.xhtml",
            CompressionMethod::Deflated,
            first_chapter,
        ),
        (
            "OEBPS/ch2.xhtml",
            CompressionMethod::Deflated,
            SMALL_CHAPTER.as_bytes(),
        ),
        (
            "OEBPS/ch3.xhtml",
            CompressionMethod::Deflated,
            SMALL_CHAPTER.as_bytes(),
        ),
    ])
}

async fn reader_page(app: &TestApp, file_id: uuid::Uuid) -> (StatusCode, String) {
    let response = send(app, &format!("/reader/{file_id}")).await;
    let status = response.status();
    (status, String::from_utf8(body_of(response).await).unwrap())
}

#[tokio::test]
async fn the_reader_page_counts_chapters_from_the_spine_when_the_first_chapter_cannot_be_read() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        three_chapter_epub(b"<html><body><p>\xff\xfe not text</p></body></html>"),
    )
    .await;

    for first_chapter in [None, Some(oversized_document())] {
        if let Some(document) = &first_chapter {
            replace_stored_book(&app, file_id, &three_chapter_epub(document)).await;
        }
        let (status, html) = reader_page(&app, file_id).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            html.contains(">1 / 3<") && !html.contains(">1 / 1<"),
            "{html:.2000}"
        );
        let second = send(&app, &format!("/api/books/{file_id}/chapter/1")).await;
        assert_eq!(second.status(), StatusCode::OK);
        let first = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
        assert!(first.status().is_client_error(), "{}", first.status());
    }
}

#[tokio::test]
async fn the_reader_page_reports_a_package_that_cannot_be_read_instead_of_a_single_chapter() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, three_chapter_epub(SMALL_CHAPTER.as_bytes())).await;
    replace_stored_book(&app, file_id, &parameter_entity_epub(11)).await;

    let (status, html) = reader_page(&app, file_id).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!html.contains("chapter-label"), "{html:.2000}");
}

fn document_of_exactly_the_reader_cap(filler: u8, wrapped: bool) -> Vec<u8> {
    if !wrapped {
        return vec![filler; MAX_READER_DOCUMENT_BYTES as usize];
    }
    let mut chapter = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>"#.to_vec();
    let tail = b"</p></body></html>";
    chapter.resize(MAX_READER_DOCUMENT_BYTES as usize - tail.len(), filler);
    chapter.extend_from_slice(tail);
    chapter
}

#[tokio::test]
async fn a_chapter_at_the_reader_cap_is_served_by_the_chapter_route_whatever_it_escapes_to() {
    let app = TestApp::builder().file_database().build().await;
    for (filler, wrapped) in [(b'"', false), (b'\n', false), (b'"', true), (b'\\', true)] {
        let chapter = document_of_exactly_the_reader_cap(filler, wrapped);
        let file_id = upload_epub(
            &app,
            epub_with_extra(&[("OEBPS/ch1.xhtml", CompressionMethod::Deflated, &chapter)]),
        )
        .await;
        drop(chapter);

        let resource = send(
            &app,
            &format!("/api/books/{file_id}/content/OEBPS/ch1.xhtml"),
        )
        .await;
        assert_eq!(
            resource.status(),
            StatusCode::OK,
            "filler {filler:#x}: resource route"
        );
        drop(body_of(resource).await);

        let response = send(&app, &format!("/api/books/{file_id}/chapter/0")).await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "filler {filler:#x}: chapter route"
        );
        let parsed: serde_json::Value = serde_json::from_slice(&body_of(response).await).unwrap();
        let html = parsed["html_content"].as_str().unwrap();
        assert_eq!(
            html.len(),
            MAX_READER_DOCUMENT_BYTES as usize,
            "filler {filler:#x}"
        );
        assert_eq!(
            app.state.reader_gates.memory.available_bytes(),
            ReaderQuotas::DEFAULT.render_budget_bytes
        );
    }
}
