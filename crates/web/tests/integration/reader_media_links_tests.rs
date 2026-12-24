use crate::support::reader_fixtures::{epub_with_extra, SMALL_CHAPTER};
use crate::support::{upload_epub, TestApp};
use axum::body::Body;
use axum::http::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use tower::ServiceExt;
use url::Url;
use zip::CompressionMethod;

const BROWSER_DOCUMENT_ACCEPT: &str =
    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const BROWSER_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const BROWSER_STYLE_ACCEPT: &str = "text/css,*/*;q=0.1";
const MIB: usize = 1024 * 1024;

async fn get(app: &TestApp, uri: &str, accept: &str) -> Response {
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, accept)
                .body(Body::empty())
                .unwrap(),
        )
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

fn content_type(response: &Response) -> String {
    response.headers()[CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_string()
}

fn package(manifest: &str, spine: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Link Probe</dc:title><dc:creator>Link Author</dc:creator><dc:identifier id="id">link-probe</dc:identifier><dc:language>en</dc:language></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    )
}

fn book_with(manifest: &str, spine: &str, entries: &[(&str, &[u8])]) -> Vec<u8> {
    let opf = package(manifest, spine);
    let mut all: Vec<(&str, CompressionMethod, &[u8])> = vec![(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        opf.as_bytes(),
    )];
    all.extend(
        entries
            .iter()
            .map(|(name, bytes)| (*name, CompressionMethod::Deflated, *bytes)),
    );
    epub_with_extra(&all)
}

fn chapter(head: &str, body: &str) -> Vec<u8> {
    format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title>{head}</head><body>{body}</body></html>"#)
        .into_bytes()
}

const SPACED_PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nspaced-picture";
const CLIMBED_PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nclimbed-picture";
const STYLE: &[u8] = b"p { color: teal; }";

fn linked_book() -> Vec<u8> {
    let spaced = chapter(
        r#"<link rel="stylesheet" type="text/css" href="./style/main.css"/>"#,
        r#"<p>spaced chapter</p><img src="img/a%20b.png" alt=""/>"#,
    );
    let dotted = chapter(
        "",
        r#"<p>dotted chapter</p><img src="x/../pic.png" alt=""/>"#,
    );
    let climbed = chapter("", "<p>climbed chapter</p>");
    book_with(
        r#"<item id="spaced" href="big%20doc.xhtml" media-type="application/xhtml+xml"/><item id="dotted" href="./dot.xhtml" media-type="application/xhtml+xml"/><item id="climbed" href="x/../up.xhtml" media-type="application/xhtml+xml"/><item id="art" href="img/a%20b.png" media-type="image/png"/><item id="pic" href="x/../pic.png" media-type="image/png"/><item id="css" href="./style/./main.css" media-type="text/css"/>"#,
        r#"<itemref idref="spaced"/><itemref idref="dotted"/><itemref idref="climbed"/>"#,
        &[
            ("OEBPS/big doc.xhtml", &spaced),
            ("OEBPS/dot.xhtml", &dotted),
            ("OEBPS/up.xhtml", &climbed),
            ("OEBPS/img/a b.png", SPACED_PICTURE),
            ("OEBPS/pic.png", CLIMBED_PICTURE),
            ("OEBPS/style/main.css", STYLE),
        ],
    )
}

fn linked_resources(document: &str) -> Vec<String> {
    let mut found = Vec::new();
    for attribute in [" src=\"", " href=\""] {
        let mut rest = document;
        while let Some(start) = rest.find(attribute) {
            let value = &rest[start + attribute.len()..];
            let end = value.find('"').unwrap();
            found.push(value[..end].to_string());
            rest = &value[end..];
        }
    }
    found
}

fn expected_resource(link: &str) -> (&'static str, &'static [u8], &'static str) {
    match link {
        "./style/main.css" => ("text/css; charset=utf-8", STYLE, BROWSER_STYLE_ACCEPT),
        "img/a%20b.png" => ("image/png", SPACED_PICTURE, BROWSER_IMAGE_ACCEPT),
        "x/../pic.png" => ("image/png", CLIMBED_PICTURE, BROWSER_IMAGE_ACCEPT),
        other => panic!("unexpected link {other}"),
    }
}

#[tokio::test]
async fn chapters_named_by_encoded_or_dotted_hrefs_render_with_their_images_and_styles() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(&app, linked_book()).await;
    let origin = Url::parse("http://localhost/").unwrap();
    let pages = [
        ("spaced chapter", 2),
        ("dotted chapter", 1),
        ("climbed chapter", 0),
    ];

    for (page, (marker, link_count)) in pages.into_iter().enumerate() {
        let response = get(
            &app,
            &format!("/api/books/{file_id}/chapter/{page}"),
            "application/json",
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "chapter {page}");
        let json: serde_json::Value = serde_json::from_slice(&body_of(response).await).unwrap();
        assert!(
            json["html_content"].as_str().unwrap().contains(marker),
            "chapter {page}: {json}"
        );

        let redirect = get(
            &app,
            &format!("/api/books/{file_id}/chapter-html/{page}"),
            BROWSER_DOCUMENT_ACCEPT,
        )
        .await;
        assert_eq!(
            redirect.status(),
            StatusCode::TEMPORARY_REDIRECT,
            "chapter-html {page}"
        );
        let location = redirect.headers()[LOCATION].to_str().unwrap().to_string();
        let document = get(&app, &location, BROWSER_DOCUMENT_ACCEPT).await;
        assert_eq!(document.status(), StatusCode::OK, "{location}");
        let document = String::from_utf8(body_of(document).await).unwrap();
        assert!(document.contains(marker), "{location}: {document}");

        let links = linked_resources(&document);
        assert_eq!(links.len(), link_count, "{location}: {links:?}");
        let document_url = origin.join(&location).unwrap();
        for link in links {
            let (mime, bytes, accept) = expected_resource(&link);
            let resolved = document_url.join(&link).unwrap();
            let response = get(&app, resolved.path(), accept).await;
            assert_eq!(
                response.status(),
                StatusCode::OK,
                "{link} -> {}",
                resolved.path()
            );
            assert_eq!(content_type(&response), mime, "{link}");
            assert_eq!(body_of(response).await, bytes, "{link}");
        }
    }
}

async fn upload_status(app: &TestApp, epub: Vec<u8>) -> (StatusCode, String) {
    let boundary = "links-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"links.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").into_bytes();
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(ACCEPT, "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    (status, String::from_utf8(body_of(response).await).unwrap())
}

fn oversized_xml_document() -> Vec<u8> {
    let mut document = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>"#.to_vec();
    document.resize(17 * MIB, b'x');
    document.extend_from_slice(b"</p></body></html>");
    document
}

#[tokio::test]
async fn an_oversized_document_behind_an_encoded_or_dotted_href_is_refused_at_upload() {
    let app = TestApp::builder().file_database().build().await;
    let oversized = oversized_xml_document();
    for (href, entry_name) in [
        ("big%20doc.xml", "OEBPS/big doc.xml"),
        ("./big.xml", "OEBPS/big.xml"),
        ("x/../big.xml", "OEBPS/big.xml"),
    ] {
        let epub = book_with(
            &format!(
                r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="big" href="{href}" media-type="application/xhtml+xml"/>"#
            ),
            r#"<itemref idref="ch1"/><itemref idref="big"/>"#,
            &[
                ("OEBPS/ch1.xhtml", SMALL_CHAPTER.as_bytes()),
                (entry_name, &oversized),
            ],
        );
        let (status, message) = upload_status(&app, epub).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{href}: {message}"
        );
        assert!(message.contains(entry_name), "{href}: {message}");
    }
}

#[tokio::test]
async fn a_manifest_href_that_climbs_out_of_the_archive_is_refused() {
    let app = TestApp::builder().file_database().build().await;
    for href in [
        "../../outside.png",
        "x/../../../outside.png",
        "%2E%2E/%2E%2E/outside.png",
    ] {
        let epub = book_with(
            &format!(
                r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="out" href="{href}" media-type="image/png"/>"#
            ),
            r#"<itemref idref="ch1"/>"#,
            &[
                ("OEBPS/ch1.xhtml", SMALL_CHAPTER.as_bytes()),
                ("outside.png", CLIMBED_PICTURE),
            ],
        );
        let (status, message) = upload_status(&app, epub).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{href}: {message}"
        );
        assert!(message.contains("outside the archive"), "{href}: {message}");
    }
}

fn media_bytes(seed: u32, length: usize) -> Vec<u8> {
    (0..length as u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) ^ seed) as u8)
        .collect()
}

fn media_book(entries: &[(&str, &[u8])], manifest: &str) -> Vec<u8> {
    let mut all = vec![("OEBPS/ch1.xhtml", SMALL_CHAPTER.as_bytes())];
    all.extend_from_slice(entries);
    book_with(
        &format!(
            r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>{manifest}"#
        ),
        r#"<itemref idref="ch1"/>"#,
        &all,
    )
}

const BROWSER_MEDIA_ACCEPT: &str = "*/*";

async fn get_range(app: &TestApp, uri: &str, range: &str) -> Response {
    app.router
        .clone()
        .oneshot(
            Request::builder()
                .uri(uri)
                .header(ACCEPT, BROWSER_MEDIA_ACCEPT)
                .header("Range", range)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn embedded_audio_and_video_are_served_with_their_manifest_media_type() {
    let app = TestApp::builder().file_database().build().await;
    let track = media_bytes(1, 300 * 1024);
    let clip = media_bytes(2, 200 * 1024);
    let narration = media_bytes(3, 64 * 1024);
    let file_id = upload_epub(
        &app,
        media_book(
            &[
                ("OEBPS/media/track 1.mp3", &track),
                ("OEBPS/media/clip.mp4", &clip),
                ("OEBPS/media/narration.bin", &narration),
            ],
            r#"<item id="track" href="media/track%201.mp3" media-type="audio/mpeg"/><item id="clip" href="./media/clip.mp4" media-type="video/mp4"/><item id="narration" href="media/narration.bin" media-type="Audio/MP4; codecs=mp4a.40.2"/>"#,
        ),
    )
    .await;
    let granted = crate::support::reader_fixtures::granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        for (name, mime, bytes) in [
            ("media/track%201.mp3", "audio/mpeg", &track),
            ("media/clip.mp4", "video/mp4", &clip),
            ("media/narration.bin", "audio/mp4", &narration),
        ] {
            let uri = format!("{prefix}{name}");
            let whole = get(&app, &uri, BROWSER_MEDIA_ACCEPT).await;
            assert_eq!(whole.status(), StatusCode::OK, "{uri}");
            assert_eq!(content_type(&whole), mime, "{uri}");
            assert_eq!(
                whole.headers()["x-content-type-options"],
                "nosniff",
                "{uri}"
            );
            assert_eq!(&body_of(whole).await, bytes, "{uri}");

            let ranged = get_range(&app, &uri, "bytes=1000-").await;
            assert_eq!(ranged.status(), StatusCode::PARTIAL_CONTENT, "{uri}");
            assert_eq!(content_type(&ranged), mime, "{uri}");
            assert_eq!(body_of(ranged).await, bytes[1000..], "{uri}");
        }
    }
}

const SCRIPT_DOCUMENT: &[u8] =
    br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><script>parent.stolen = 1;</script><p onclick="steal()">declared html</p></body></html>"#;

#[tokio::test]
async fn a_manifest_type_never_lifts_the_sandbox_from_a_script() {
    let app = TestApp::builder().file_database().build().await;
    let file_id = upload_epub(
        &app,
        media_book(
            &[
                ("OEBPS/js/evil.js", SCRIPT_DOCUMENT),
                ("OEBPS/js/run.js", b"parent.stolen = 1;"),
                ("OEBPS/js/plain.js", b"parent.stolen = 1;"),
            ],
            r#"<item id="evil" href="js/evil.js" media-type="text/html"/><item id="run" href="js/run.js" media-type="application/javascript"/><item id="plain" href="js/plain.js" media-type="text/plain"/>"#,
        ),
    )
    .await;
    let granted = crate::support::reader_fixtures::granted_prefix(&app, file_id).await;
    let authenticated = format!("/api/books/{file_id}/content/OEBPS/");

    for prefix in [granted.as_str(), authenticated.as_str()] {
        for (name, mime) in [
            ("js/evil.js", "text/html; charset=utf-8"),
            ("js/run.js", "application/octet-stream"),
            ("js/plain.js", "application/octet-stream"),
        ] {
            let uri = format!("{prefix}{name}");
            let response = get(&app, &uri, BROWSER_DOCUMENT_ACCEPT).await;
            assert_eq!(response.status(), StatusCode::OK, "{uri}");
            assert_eq!(content_type(&response), mime, "{uri}");
            let policy = response.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .to_string();
            assert!(
                policy.starts_with("sandbox allow-same-origin;")
                    && policy.contains("default-src 'none'"),
                "{uri}: {policy}"
            );
            assert!(
                !policy.contains("allow-scripts") && !policy.contains("script-src"),
                "{uri}: {policy}"
            );
            assert_eq!(
                response.headers()["x-content-type-options"],
                "nosniff",
                "{uri}"
            );
            let body = String::from_utf8(body_of(response).await).unwrap();
            if mime.starts_with("text/html") {
                assert!(body.contains("declared html"), "{uri}: {body}");
                assert!(
                    !body.contains("<script") && !body.contains("onclick"),
                    "{uri}: {body}"
                );
            }
        }
    }
}
