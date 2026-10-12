use domain::{DomainError, ExtractedMetadata, FormatExtractor};
use infrastructure::EpubExtractor;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c</title></head><body><p>x</p></body></html>"#;
const CHAPTER_ITEM: &str = r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>"#;
const SPINE: &str = r#"<spine><itemref idref="ch1"/></spine>"#;

fn package(version: &str, metadata: &str, manifest: &str, rest: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="{version}" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf"><dc:identifier id="id">urn:uuid:probe</dc:identifier><dc:language>en</dc:language>{metadata}</metadata><manifest>{CHAPTER_ITEM}{manifest}</manifest>{rest}</package>"#
    )
}

fn epub_file(opf: &str, extra: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    let entries = [
        ("META-INF/container.xml", CONTAINER.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/ch1.xhtml", CHAPTER.as_bytes()),
    ];
    for (name, content) in entries.iter().chain(extra) {
        writer.start_file(*name, deflated).unwrap();
        writer.write_all(content).unwrap();
    }
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&writer.finish().unwrap().into_inner()).unwrap();
    file
}

async fn extract(opf: &str, extra: &[(&str, &[u8])]) -> Result<ExtractedMetadata, DomainError> {
    let epub = epub_file(opf, extra);
    EpubExtractor::new().extract_from_path(epub.path()).await
}

fn extraction_message(outcome: Result<ExtractedMetadata, DomainError>) -> String {
    match outcome {
        Err(DomainError::ExtractionError(message)) => message,
        Err(other) => panic!("expected an extraction error, got {other:?}"),
        Ok(metadata) => panic!("expected an extraction error, got the book '{}'", metadata.title),
    }
}

#[tokio::test]
async fn repeated_structural_elements_are_refused() {
    let metadata = "<dc:title>Twice</dc:title><dc:creator>Someone</dc:creator>";
    let cases = [
        ("spine", package("2.0", metadata, "", &format!("{SPINE}<spine></spine>"))),
        ("manifest", package("2.0", metadata, "", &format!("<manifest></manifest>{SPINE}"))),
        ("metadata", package("2.0", metadata, "", &format!("<metadata></metadata>{SPINE}"))),
        ("package", package("2.0", metadata, "", &format!("{SPINE}<package/>"))),
    ];
    for (element, opf) in cases {
        let message = extraction_message(extract(&opf, &[]).await);
        assert!(message.contains(&format!("more than one <{element}>")), "{element}: {message}");
    }
}

#[tokio::test]
async fn repeated_manifest_ids_are_refused() {
    let opf = package(
        "2.0",
        "<dc:title>Twice</dc:title><dc:creator>Someone</dc:creator>",
        r#"<item id="ch1" href="other.xhtml" media-type="application/xhtml+xml"/>"#,
        SPINE,
    );

    let message = extraction_message(extract(&opf, &[]).await);

    assert!(message.contains("manifest id 'ch1' more than once"), "{message}");
}

#[tokio::test]
async fn deeply_nested_package_documents_are_refused() {
    let levels = 10_000;
    let nested = format!("{}{}", "<a>".repeat(levels), "</a>".repeat(levels));
    let opf = package(
        "2.0",
        "<dc:title>Deep</dc:title><dc:creator>Someone</dc:creator>",
        "",
        &format!("{SPINE}{nested}"),
    );

    let message = extraction_message(extract(&opf, &[]).await);

    assert!(message.contains("nests elements deeper than"), "{message}");
}
