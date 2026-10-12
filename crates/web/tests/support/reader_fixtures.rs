use super::{minimal_epub, TestApp};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::io::{Cursor, Read, Write};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const SMALL_CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Ch</title></head><body><p>small</p></body></html>"#;

pub fn epub_with_extra(entries: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
    let base = minimal_epub("Limits Probe", "Limit Author", SMALL_CHAPTER);
    let mut source = ZipArchive::new(Cursor::new(base)).unwrap();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let name = entry.name().to_string();
        if entries.iter().any(|(replaced, _, _)| *replaced == name) {
            continue;
        }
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

pub async fn granted_prefix(app: &TestApp, file_id: uuid::Uuid) -> String {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/books/{file_id}/chapter-html/0"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = response.headers().get("location").unwrap().to_str().unwrap();
    location.trim_end_matches("ch1.xhtml").to_string()
}

pub async fn replace_stored_book(app: &TestApp, file_id: uuid::Uuid, epub: &[u8]) {
    let stored = app.state.file_repo.get_by_id(file_id).await.unwrap().unwrap();
    let local_path = app.state.file_storage.get_local_path(&stored.file_path).unwrap();
    std::fs::write(local_path, epub).unwrap();
}
