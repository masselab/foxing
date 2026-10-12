use domain::{DomainError, ExtractedMetadata, FormatExtractor};
use infrastructure::EpubExtractor;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c</title></head><body><p>x</p></body></html>"#;
const PNG_COVER: &[u8] = b"\x89PNG\r\n\x1a\nepub3-cover-bytes";
const JPEG_COVER: &[u8] = b"\xff\xd8\xffepub2-cover-bytes";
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
async fn epub3_cover_image_property_names_the_cover_without_a_cover_meta() {
    let opf = package(
        "3.0",
        "<dc:title>Third Edition</dc:title><dc:creator>Ada Lovelace</dc:creator>",
        r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="art" href="images/art.png" media-type="image/png" properties="svg cover-image"/>"#,
        SPINE,
    );

    let metadata = extract(&opf, &[("OEBPS/images/art.png", PNG_COVER)]).await.unwrap();

    assert_eq!(metadata.title, "Third Edition");
    assert_eq!(metadata.author, "Ada Lovelace");
    let cover = metadata.cover_image.expect("cover-image item is the cover");
    assert_eq!(cover.data, PNG_COVER);
    assert_eq!(cover.mime_type, "image/png");
    assert_eq!(cover.extension, "png");
}

#[tokio::test]
async fn epub3_keeps_the_first_creator_and_cleans_the_description() {
    let opf = package(
        "3.0",
        r##"<dc:title>  Shared Work  </dc:title><dc:creator id="a1">  Grace Hopper </dc:creator><dc:creator id="a2">Second Author</dc:creator><meta refines="#a1" property="role" scheme="marc:relators">aut</meta><dc:description>&lt;p&gt;First &lt;b&gt;line&lt;/b&gt;&lt;/p&gt;&lt;p&gt;Second&amp;amp;line&lt;/p&gt;</dc:description><dc:description>Ignored</dc:description>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    assert_eq!(metadata.title, "Shared Work");
    assert_eq!(metadata.author, "Grace Hopper");
    assert_eq!(metadata.description.as_deref(), Some("First line\n\nSecond&line"));
    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn epub2_cover_meta_names_the_manifest_item_holding_the_cover() {
    let opf = package(
        "2.0",
        r#"<dc:title>Second Edition</dc:title><dc:creator opf:role="aut">Mary Shelley</dc:creator><meta name="cover" content="cover-jpg"/><dc:description><![CDATA[Plain words]]></dc:description>"#,
        r#"<item id="cover-jpg" href="cover.jpeg" media-type="image/jpeg"/>"#,
        SPINE,
    );

    let metadata = extract(&opf, &[("OEBPS/cover.jpeg", JPEG_COVER)]).await.unwrap();

    assert_eq!(metadata.author, "Mary Shelley");
    assert_eq!(metadata.description.as_deref(), Some("Plain words"));
    let cover = metadata.cover_image.expect("meta cover names the cover");
    assert_eq!(cover.data, JPEG_COVER);
    assert_eq!(cover.extension, "jpg");
}

#[tokio::test]
async fn a_cover_meta_naming_no_manifest_item_adds_the_book_without_a_cover() {
    let opf = package(
        "2.0",
        r#"<dc:title>Lost Cover</dc:title><dc:creator>Someone</dc:creator><meta name="cover" content="images/cover.jpg"/>"#,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[("OEBPS/images/cover.jpg", JPEG_COVER)]).await.unwrap();

    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn missing_or_blank_title_and_creator_are_refused() {
    let without_creator = package("3.0", "<dc:title>Lonely</dc:title>", "", SPINE);
    assert!(extraction_message(extract(&without_creator, &[]).await).contains("'creator'"));
    let blank_title = package("3.0", "<dc:title>   </dc:title><dc:creator>Someone</dc:creator>", "", SPINE);
    assert!(extraction_message(extract(&blank_title, &[]).await).contains("'title'"));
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

#[tokio::test]
async fn malformed_package_xml_is_refused_with_an_xml_error() {
    let metadata = "<dc:title>Broken</dc:title><dc:creator>Someone</dc:creator>";
    let two_chapters = r#"<item id="ch2" href="ch2.xhtml" media-type="application/xhtml+xml"/>"#;
    let cases = [
        package("2.0", metadata, two_chapters, r#"<spine><itemref idref="ch1"/><itemref idref="ch2" linear="no&"/></spine>"#),
        package("2.0", metadata, "", &format!("{SPINE}<guide>Tom &mdash; Jerry</guide>")),
        package("2.0", &format!("{metadata}<dc:description>Tom &mdash; Jerry</dc:description>"), "", SPINE),
        package("2.0", metadata, "", SPINE).replace("</package>", r#"<guide><reference type="x" href="ch1.xhtml">"#),
    ];
    for opf in cases {
        let message = extraction_message(extract(&opf, &[("OEBPS/ch2.xhtml", CHAPTER.as_bytes())]).await);
        assert!(message.contains("'OEBPS/content.opf' is not well-formed XML"), "{message}");
    }
}

fn with_doctype(doctype: &str) -> String {
    package("2.0", "<dc:title>Doctype Probe</dc:title><dc:creator>Someone</dc:creator>", "", SPINE)
        .replacen("<package", &format!("{doctype}<package"), 1)
}

#[tokio::test]
async fn package_documents_whose_doctype_has_an_internal_subset_are_refused() {
    let doctypes = [
        r#"<!DOCTYPE package [<!ENTITY e "expanded">]>"#,
        r#"<!DOCTYPE package PUBLIC "+//ISBN 0-9673008-1-9//DTD OEB 1.2 Package//EN" "oebpkg12.dtd" [<!ENTITY e "x">]>"#,
        r#"<!DOCTYPE package SYSTEM "a]b.dtd" []>"#,
    ];
    for doctype in doctypes {
        let message = extraction_message(extract(&with_doctype(doctype), &[]).await);
        assert!(message.contains("'OEBPS/content.opf' declares a DOCTYPE with an internal subset"), "{message}");
    }
}

#[tokio::test]
async fn package_documents_whose_doctype_has_only_an_external_id_are_read() {
    let doctypes = [
        r#"<!DOCTYPE package PUBLIC "+//ISBN 0-9673008-1-9//DTD OEB 1.2 Package//EN" "http://openebook.org/dtds/oeb-1.2/oebpkg12.dtd">"#,
        r#"<!DOCTYPE package SYSTEM "http://127.0.0.1:9/never-fetched.dtd">"#,
        r#"<!DOCTYPE package SYSTEM '/nonexistent/never-opened[1].dtd'>"#,
        "<!DOCTYPE package>",
    ];
    for doctype in doctypes {
        let metadata = extract(&with_doctype(doctype), &[]).await.unwrap();
        assert_eq!(metadata.title, "Doctype Probe", "{doctype}");
    }
}

#[tokio::test]
async fn namespaces_in_scope_are_limited_to_32() {
    let declarations = |count: usize| -> String { (0..count).map(|index| format!(r#" xmlns:n{index}="u:{index}""#)).collect() };
    let metadata = "<dc:title>Namespaces</dc:title><dc:creator>Someone</dc:creator>";
    let with_namespaces = |count: usize| package("2.0", metadata, "", SPINE).replacen("<package", &format!("<package{}", declarations(count)), 1);

    assert!(extract(&with_namespaces(27), &[]).await.is_ok());
    let message = extraction_message(extract(&with_namespaces(28), &[]).await);
    assert!(message.contains("more than 32 XML namespaces in scope"), "{message}");
}

#[tokio::test]
async fn oversized_attributes_and_attribute_counts_are_refused() {
    let metadata = "<dc:title>Attributes</dc:title><dc:creator>Someone</dc:creator>";
    let long_value = package("2.0", metadata, "", &format!(r#"{SPINE}<x v="{}"/>"#, "v".repeat(128 * 1024)));
    let many: String = (0..257).map(|index| format!(r#" a{index}="1""#)).collect();
    let many_attributes = package("2.0", metadata, "", &format!("{SPINE}<x{many}/>"));

    for opf in [long_value, many_attributes] {
        let message = extraction_message(extract(&opf, &[]).await);
        assert!(message.contains("exceeds the package parser limits"), "{message}");
    }
}
