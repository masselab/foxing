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
        let name = entry.name().unwrap().into_owned();
        if entries.iter().any(|(replaced, _, _)| *replaced == name) {
            continue;
        }
        let method = entry.compression();
        let mut content = Vec::new();
        entry.read_to_end(&mut content).unwrap();
        writer
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(method),
            )
            .unwrap();
        writer.write_all(&content).unwrap();
    }
    for (name, method, content) in entries {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(*method),
            )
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
    let location = response
        .headers()
        .get("location")
        .unwrap()
        .to_str()
        .unwrap();
    location.trim_end_matches("ch1.xhtml").to_string()
}

pub async fn replace_stored_book(app: &TestApp, file_id: uuid::Uuid, epub: &[u8]) {
    let stored = app
        .state
        .file_repo
        .get_by_id(file_id)
        .await
        .unwrap()
        .unwrap();
    let local_path = app
        .state
        .file_storage
        .get_local_path(&stored.file_path)
        .unwrap();
    std::fs::write(local_path, epub).unwrap();
}

pub fn epub_with_spine_document(href: &str, media_type: &str, document: &[u8]) -> Vec<u8> {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Spine Probe</dc:title><dc:creator>Spine Author</dc:creator><dc:identifier id="id">spine-probe</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="big" href="{href}" media-type="{media_type}"/></manifest><spine><itemref idref="ch1"/><itemref idref="big"/></spine></package>"#
    );
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        (
            &format!("OEBPS/{href}"),
            CompressionMethod::Deflated,
            document,
        ),
    ])
}

pub fn oversized_document() -> Vec<u8> {
    let mut document = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>"#.to_vec();
    document.resize(17 * 1024 * 1024, b'x');
    document.extend_from_slice(b"</p></body></html>");
    document
}

pub const PACKAGE_CAP_EXCEEDED: usize = 5 * 1024 * 1024;

pub fn package_with_padding(padding_bytes: usize, spine_toc: &str) -> Vec<u8> {
    let mut opf = br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">"#.to_vec();
    opf.resize(opf.len() + padding_bytes, b' ');
    opf.extend_from_slice(format!(r#"<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Package Probe</dc:title><dc:creator>Package Author</dc:creator><dc:identifier id="id">package-probe</dc:identifier><dc:language>en</dc:language></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine{spine_toc}><itemref idref="ch1"/></spine></package>"#).as_bytes());
    opf
}

pub fn epub_with_large_package(padding_bytes: usize) -> Vec<u8> {
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &package_with_padding(padding_bytes, ""),
    )])
}

pub fn epub_with_large_toc(ncx_bytes: usize) -> Vec<u8> {
    let mut ncx = br#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>t</text></docTitle>"#.to_vec();
    ncx.resize(ncx.len() + ncx_bytes, b' ');
    ncx.extend_from_slice(b"<navMap/></ncx>");
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            &package_with_padding(0, r#" toc="ncx""#),
        ),
        ("OEBPS/toc.ncx", CompressionMethod::Deflated, &ncx),
    ])
}

pub fn understate_entry_size(mut epub: Vec<u8>, entry_name: &str, declared: u32) -> Vec<u8> {
    let headers = [
        (*b"PK\x03\x04", 26usize, 30usize, 22usize),
        (*b"PK\x01\x02", 28, 46, 24),
    ];
    for (signature, name_length_offset, name_offset, size_offset) in headers {
        let offsets: Vec<usize> = epub
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == signature)
            .map(|(offset, _)| offset)
            .collect();
        for offset in offsets {
            let length_field = offset + name_length_offset;
            let name_length =
                u16::from_le_bytes([epub[length_field], epub[length_field + 1]]) as usize;
            let name_start = offset + name_offset;
            if epub.get(name_start..name_start + name_length) == Some(entry_name.as_bytes()) {
                let size_field = offset + size_offset;
                epub[size_field..size_field + 4].copy_from_slice(&declared.to_le_bytes());
            }
        }
    }
    epub
}

pub fn epub_with_lying_package() -> Vec<u8> {
    understate_entry_size(
        epub_with_large_package(8 * 1024 * 1024),
        "OEBPS/content.opf",
        1000,
    )
}

pub fn epub_with_cover(cover: &[u8]) -> Vec<u8> {
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Cover Probe</dc:title><dc:creator>Cover Author</dc:creator><dc:identifier id="id">cover-probe</dc:identifier><meta name="cover" content="cover"/></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="cover" href="cover.jpg" media-type="image/jpeg"/></manifest><spine><itemref idref="ch1"/></spine></package>"#;
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        ("OEBPS/cover.jpg", CompressionMethod::Deflated, cover),
    ])
}

pub fn epub_with_package_body(package_body: &str) -> Vec<u8> {
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Package Probe</dc:title><dc:creator>Package Author</dc:creator><dc:identifier id="id">package-probe</dc:identifier></metadata>{package_body}</package>"#
    );
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        opf.as_bytes(),
    )])
}

pub fn epub3_with_cover_image(cover: &[u8]) -> Vec<u8> {
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Cover Three</dc:title><dc:creator>First Author</dc:creator><dc:creator>Second Author</dc:creator><dc:identifier id="id">cover-three</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="art" href="art.png" media-type="image/png" properties="cover-image"/></manifest><spine><itemref idref="ch1"/></spine></package>"#;
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        ("OEBPS/art.png", CompressionMethod::Deflated, cover),
    ])
}

pub fn element_dense_epub() -> Vec<u8> {
    let budget = 4 * 1024 * 1024 - 4096;
    let opf_head = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Dense Probe</dc:title><dc:creator>Dense Author</dc:creator><dc:identifier id="id">dense</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="ncx"><itemref idref="ch1"/></spine><x>"#;
    let opf_tail = "</x></package>";
    let ncx_head = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head></head><docTitle><text>t</text></docTitle><navMap>"#;
    let ncx_tail = "</navMap></ncx>";
    let dense = |head: &str, tail: &str| {
        let elements = (budget - head.len() - tail.len()) / 4;
        format!("{head}{}{tail}", "<a/>".repeat(elements))
    };
    let opf = dense(opf_head, opf_tail);
    let ncx = dense(ncx_head, ncx_tail);
    epub_with_extra(&[
        (
            "OEBPS/content.opf",
            CompressionMethod::Deflated,
            opf.as_bytes(),
        ),
        ("OEBPS/toc.ncx", CompressionMethod::Deflated, ncx.as_bytes()),
    ])
}
