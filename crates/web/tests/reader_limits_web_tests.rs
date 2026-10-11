mod support;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use bytes::Bytes;
use domain::{DomainError, MAX_READER_DOCUMENT_BYTES};
use http_body_util::BodyExt;
use std::io::{Cursor, Read, Write};
use std::time::Duration;
use support::{minimal_epub, upload_epub, TestApp};
use tower::ServiceExt;
use web::routes::reader_content::{body_holding_permit, DocumentRenderGate};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>small</p></body></html>"#;
const IDLE_RESOURCE_REQUESTS: usize = 6;

fn epub_with_extra(entries: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
    let base = minimal_epub("Limits Probe", "Limit Author", CHAPTER);
    let mut source = ZipArchive::new(Cursor::new(base)).unwrap();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let name = entry.name().to_string();
        let method = entry.compression();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        writer
            .start_file(name, SimpleFileOptions::default().compression_method(method))
            .unwrap();
        writer.write_all(&content).unwrap();
    }
    for (name, method, content) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default().compression_method(*method))
            .unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

async fn send(app: &TestApp, uri: &str) -> Response {
    app.router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body_of(response: Response) -> Vec<u8> {
    response.into_body().collect().await.unwrap().to_bytes().to_vec()
}

async fn granted_prefix(app: &TestApp, file_id: uuid::Uuid) -> String {
    let response = send(app, &format!("/api/books/{file_id}/chapter-html/0")).await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = response.headers().get("location").unwrap().to_str().unwrap();
    location.trim_end_matches("ch1.xhtml").to_string()
}

#[tokio::test]
async fn oversized_documents_are_refused_with_413_on_both_reader_routes() {
    let app = TestApp::new().await;
    let oversized = vec![b'x'; MAX_READER_DOCUMENT_BYTES as usize + 1];
    let file_id = upload_epub(
        &app,
        epub_with_extra(&[("OEBPS/big.xhtml", CompressionMethod::Deflated, &oversized)]),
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
    let chapter = send(&app, &format!("/api/books/{file_id}/content/OEBPS/ch1.xhtml")).await;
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
            let media: Vec<u8> = (0..2 * 1024 * 1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
            let app = TestApp::new().await;
            let epub = epub_with_extra(&[
                ("OEBPS/stored.bin", CompressionMethod::Stored, &media),
                ("OEBPS/deflated.bin", CompressionMethod::Deflated, &media),
            ]);
            let file_id = upload_epub(&app, epub.clone()).await;

            let mut idle = Vec::new();
            for entry in ["stored.bin", "deflated.bin"] {
                for _ in 0..IDLE_RESOURCE_REQUESTS {
                    let response = send(&app, &format!("/api/books/{file_id}/content/OEBPS/{entry}")).await;
                    assert_eq!(response.status(), StatusCode::OK);
                    idle.push(response);
                }
            }

            let download = tokio::time::timeout(Duration::from_secs(3), async {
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
async fn document_render_budget_is_held_until_the_response_body_is_gone() {
    let gate = DocumentRenderGate::with_budget(4 * 1024 * 1024, Duration::from_millis(100));

    let large = gate.reserve(1024 * 1024).await.unwrap();
    let small = gate.reserve(10).await.unwrap();
    assert!(matches!(gate.reserve(10).await, Err(DomainError::ServiceBusy { retry_after_seconds: 1 })));

    drop(small);
    let body = body_holding_permit(Bytes::from_static(b"<html></html>"), gate.reserve(10).await.unwrap());
    assert!(gate.reserve(10).await.is_err(), "an unsent body must keep its share of the budget");
    assert_eq!(body.collect().await.unwrap().to_bytes(), Bytes::from_static(b"<html></html>"));
    let after_send = gate.reserve(10).await.unwrap();

    drop((large, after_send));
    let everything = gate.reserve(u64::MAX).await.unwrap();
    assert!(gate.reserve(1).await.is_err());
    drop(everything);
    assert!(gate.reserve(3 * 1024 * 1024).await.is_ok());
}
