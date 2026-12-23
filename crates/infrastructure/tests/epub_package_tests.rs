use domain::{ContributorRole, DomainError, ExtractedMetadata, FormatExtractor};
use infrastructure::EpubExtractor;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c</title></head><body><p>x</p></body></html>"#;
const PNG_COVER: &[u8] = b"\x89PNG\r\n\x1a\nepub3-cover-bytes";
const JPEG_COVER: &[u8] = b"\xff\xd8\xffepub2-cover-bytes";
const CHAPTER_ITEM: &str =
    r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>"#;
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
    file.write_all(&writer.finish().unwrap().into_inner())
        .unwrap();
    file
}

async fn extract(opf: &str, extra: &[(&str, &[u8])]) -> Result<ExtractedMetadata, DomainError> {
    let epub = epub_file(opf, extra);
    EpubExtractor::new().extract_from_path(epub.path()).await
}

fn extraction_message(outcome: Result<ExtractedMetadata, DomainError>) -> String {
    match outcome {
        Err(DomainError::ExtractionError(message) | DomainError::UnusableMetadata(message)) => {
            message
        }
        Err(other) => panic!("expected an extraction error, got {other:?}"),
        Ok(metadata) => panic!(
            "expected an extraction error, got the book {:?}",
            metadata.title
        ),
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

    let metadata = extract(&opf, &[("OEBPS/images/art.png", PNG_COVER)])
        .await
        .unwrap();

    assert_eq!(metadata.title.as_deref(), Some("Third Edition"));
    assert_eq!(metadata.contributors[0].name, "Ada Lovelace");
    let cover = metadata.cover_image.expect("cover-image item is the cover");
    assert_eq!(cover.data, PNG_COVER);
    assert_eq!(cover.mime_type, "image/png");
    assert_eq!(cover.extension, "png");
}

#[tokio::test]
async fn epub3_keeps_every_creator_in_order_and_cleans_the_description() {
    let opf = package(
        "3.0",
        r##"<dc:title>  Shared Work  </dc:title><dc:creator id="a1">  Grace Hopper </dc:creator><dc:creator id="a2">Second Author</dc:creator><meta refines="#a1" property="role" scheme="marc:relators">aut</meta><dc:description>&lt;p&gt;First &lt;b&gt;line&lt;/b&gt;&lt;/p&gt;&lt;p&gt;Second&amp;amp;line&lt;/p&gt;</dc:description><dc:description>Ignored</dc:description>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    assert_eq!(metadata.title.as_deref(), Some("Shared Work"));
    let names: Vec<&str> = metadata
        .contributors
        .iter()
        .map(|contributor| contributor.name.as_str())
        .collect();
    assert_eq!(names, ["Grace Hopper", "Second Author"]);
    assert_eq!(
        metadata.description.as_deref(),
        Some("First line\n\nSecond&line")
    );
    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn creator_roles_and_sort_names_come_from_opf_attributes_and_epub3_refinements() {
    let opf = package(
        "3.0",
        r##"<dc:title>Le Petit Prince</dc:title><dc:creator id="saint-ex">Antoine de Saint-Exupéry</dc:creator><meta refines="#saint-ex" property="file-as">Saint-Exupéry, Antoine de</meta><dc:creator id="tr">Katherine Woods</dc:creator><meta refines="#tr" property="role" scheme="marc:relators">trl</meta><dc:contributor opf:role="ill">Uncredited Artist</dc:contributor><dc:contributor>Helper</dc:contributor><dc:creator opf:role="edt" opf:file-as="Doe, Jane">Jane Doe</dc:creator><dc:creator>   </dc:creator>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    let credits: Vec<(&str, Option<&str>, ContributorRole)> = metadata
        .contributors
        .iter()
        .map(|c| (c.name.as_str(), c.sort_name.as_deref(), c.role))
        .collect();
    assert_eq!(
        credits,
        [
            (
                "Antoine de Saint-Exupéry",
                Some("Saint-Exupéry, Antoine de"),
                ContributorRole::Author
            ),
            ("Katherine Woods", None, ContributorRole::Translator),
            ("Uncredited Artist", None, ContributorRole::Illustrator),
            ("Helper", None, ContributorRole::Contributor),
            ("Jane Doe", Some("Doe, Jane"), ContributorRole::Editor),
        ]
    );
}

#[tokio::test]
async fn epub3_collections_and_subjects_become_series_and_tags() {
    let opf = package(
        "3.0",
        r##"<dc:title>Mort</dc:title><dc:creator>Terry Pratchett</dc:creator><dc:subject> Fantasy </dc:subject><dc:subject>   </dc:subject><dc:subject>Humour</dc:subject><meta property="belongs-to-collection" id="set">Box Set</meta><meta refines="#set" property="collection-type">set</meta><meta property="belongs-to-collection" id="c1">Discworld</meta><meta refines="#c1" property="collection-type">series</meta><meta refines="#c1" property="group-position"> 4 </meta><meta name="calibre:series" content="Ignored"/>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    let series = metadata.series.expect("series");
    assert_eq!(
        (series.name.as_str(), series.index),
        ("Discworld", Some(4.0))
    );
    assert_eq!(metadata.tags, ["Fantasy", "Humour"]);
}

#[tokio::test]
async fn calibre_series_meta_is_read_when_no_collection_is_declared() {
    let opf = package(
        "2.0",
        r##"<dc:title>Sourcery</dc:title><dc:creator>Terry Pratchett</dc:creator><meta name="calibre:series" content="Discworld"/><meta name="calibre:series_index" content="5.5"/>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    let series = metadata.series.expect("series");
    assert_eq!(
        (series.name.as_str(), series.index),
        ("Discworld", Some(5.5))
    );
    assert!(metadata.tags.is_empty());

    let unnumbered = package(
        "2.0",
        r##"<dc:title>Sourcery</dc:title><dc:creator>Terry Pratchett</dc:creator><meta name="calibre:series" content="Discworld"/><meta name="calibre:series_index" content="soon"/>"##,
        "",
        SPINE,
    );
    let series = extract(&unnumbered, &[]).await.unwrap().series.unwrap();
    assert_eq!(series.index, None);
}

#[tokio::test]
async fn epub3_publication_details_and_title_sort_refinement_are_read() {
    let opf = package(
        "3.0",
        r##"<dc:title id="t1">La Huitième Couleur</dc:title><meta refines="#t1" property="file-as">Huitième Couleur, La</meta><dc:creator>Terry Pratchett</dc:creator><dc:language>fr-FR</dc:language><dc:language> en </dc:language><dc:publisher> L'Atalante </dc:publisher><dc:date>1983-11-24T00:00:00Z</dc:date><dc:identifier id="uid">urn:isbn:0-441-01359-7</dc:identifier><meta name="calibre:title_sort" content="Ignored"/>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    assert_eq!(metadata.title_sort.as_deref(), Some("Huitième Couleur, La"));
    assert_eq!(metadata.languages, ["en", "fr-FR", "en"]);
    assert_eq!(metadata.publisher.as_deref(), Some("L'Atalante"));
    assert_eq!(metadata.published.as_deref(), Some("1983-11-24T00:00:00Z"));
    assert_eq!(
        metadata.identifiers,
        [
            ("uuid".to_string(), "probe".to_string()),
            ("isbn".to_string(), "0-441-01359-7".to_string()),
        ]
    );
}

#[tokio::test]
async fn epub2_publication_date_event_and_scheme_attributes_are_read() {
    let opf = package(
        "2.0",
        r##"<dc:title>Nation</dc:title><dc:creator>Terry Pratchett</dc:creator><dc:date opf:event="modification">2020-01-01</dc:date><dc:date opf:event="publication">2008</dc:date><dc:identifier opf:scheme="ISBN">9780061433016</dc:identifier><meta name="calibre:title_sort" content="Nation (novel)"/>"##,
        "",
        SPINE,
    );

    let metadata = extract(&opf, &[]).await.unwrap();

    assert_eq!(metadata.title_sort.as_deref(), Some("Nation (novel)"));
    assert_eq!(metadata.published.as_deref(), Some("2008"));
    assert_eq!(
        metadata.identifiers,
        [
            ("uuid".to_string(), "probe".to_string()),
            ("isbn".to_string(), "9780061433016".to_string()),
        ]
    );
}

#[tokio::test]
async fn epub2_cover_meta_names_the_manifest_item_holding_the_cover() {
    let opf = package(
        "2.0",
        r#"<dc:title>Second Edition</dc:title><dc:creator opf:role="aut">Mary Shelley</dc:creator><meta name="cover" content="cover-jpg"/><dc:description><![CDATA[Plain words]]></dc:description>"#,
        r#"<item id="cover-jpg" href="cover.jpeg" media-type="image/jpeg"/>"#,
        SPINE,
    );

    let metadata = extract(&opf, &[("OEBPS/cover.jpeg", JPEG_COVER)])
        .await
        .unwrap();

    assert_eq!(metadata.contributors[0].name, "Mary Shelley");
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

    let metadata = extract(&opf, &[("OEBPS/images/cover.jpg", JPEG_COVER)])
        .await
        .unwrap();

    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn missing_or_blank_title_and_creator_are_left_out() {
    let without_creator = package("3.0", "<dc:title>Lonely</dc:title>", "", SPINE);
    let lonely = extract(&without_creator, &[]).await.unwrap();
    assert_eq!(lonely.title.as_deref(), Some("Lonely"));
    assert!(lonely.contributors.is_empty());
    let blank_title = package(
        "3.0",
        "<dc:title>   </dc:title><dc:creator>Someone</dc:creator>",
        "",
        SPINE,
    );
    let untitled = extract(&blank_title, &[]).await.unwrap();
    assert_eq!(untitled.title, None);
    assert_eq!(untitled.contributors[0].name, "Someone");
}

#[tokio::test]
async fn repeated_structural_elements_are_refused() {
    let metadata = "<dc:title>Twice</dc:title><dc:creator>Someone</dc:creator>";
    let cases = [
        (
            "spine",
            package("2.0", metadata, "", &format!("{SPINE}<spine></spine>")),
        ),
        (
            "manifest",
            package(
                "2.0",
                metadata,
                "",
                &format!("<manifest></manifest>{SPINE}"),
            ),
        ),
        (
            "metadata",
            package(
                "2.0",
                metadata,
                "",
                &format!("<metadata></metadata>{SPINE}"),
            ),
        ),
        (
            "package",
            package("2.0", metadata, "", &format!("{SPINE}<package/>")),
        ),
    ];
    for (element, opf) in cases {
        let message = extraction_message(extract(&opf, &[]).await);
        assert!(
            message.contains(&format!("more than one <{element}>")),
            "{element}: {message}"
        );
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

    assert!(
        message.contains("manifest id 'ch1' more than once"),
        "{message}"
    );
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
        package(
            "2.0",
            metadata,
            two_chapters,
            r#"<spine><itemref idref="ch1"/><itemref idref="ch2" linear="no&"/></spine>"#,
        ),
        package(
            "2.0",
            metadata,
            "",
            &format!("{SPINE}<guide>Tom &notanentity; Jerry</guide>"),
        ),
        package(
            "2.0",
            &format!("{metadata}<dc:description>Tom &notanentity; Jerry</dc:description>"),
            "",
            SPINE,
        ),
        package("2.0", metadata, "", SPINE).replace(
            "</package>",
            r#"<guide><reference type="x" href="ch1.xhtml">"#,
        ),
        package("2.0", metadata, "", &format!(r#"{SPINE}<x a="1" a="2"/>"#)),
        package("2.0", metadata, "", &format!("{SPINE}<a></b>")),
        package("2.0", metadata, "", &format!("{SPINE}<q:x/>")),
    ];
    for opf in cases {
        let message =
            extraction_message(extract(&opf, &[("OEBPS/ch2.xhtml", CHAPTER.as_bytes())]).await);
        assert!(
            message.contains("'OEBPS/content.opf' is not well-formed XML"),
            "{message}"
        );
    }
}

fn with_doctype(doctype: &str) -> String {
    package(
        "2.0",
        "<dc:title>Doctype Probe</dc:title><dc:creator>Someone</dc:creator>",
        "",
        SPINE,
    )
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
        assert!(
            message.contains("'OEBPS/content.opf' declares a DOCTYPE with an internal subset"),
            "{message}"
        );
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
        assert_eq!(
            metadata.title.as_deref(),
            Some("Doctype Probe"),
            "{doctype}"
        );
    }
}

#[tokio::test]
async fn namespaces_in_scope_are_limited_to_32() {
    let declarations = |count: usize| -> String {
        (0..count)
            .map(|index| format!(r#" xmlns:n{index}="u:{index}""#))
            .collect()
    };
    let metadata = "<dc:title>Namespaces</dc:title><dc:creator>Someone</dc:creator>";
    let with_namespaces = |count: usize| {
        package("2.0", metadata, "", SPINE).replacen(
            "<package",
            &format!("<package{}", declarations(count)),
            1,
        )
    };

    assert!(extract(&with_namespaces(27), &[]).await.is_ok());
    let message = extraction_message(extract(&with_namespaces(28), &[]).await);
    assert!(
        message.contains("more than 32 XML namespaces in scope"),
        "{message}"
    );
}

#[tokio::test]
async fn oversized_attributes_and_attribute_counts_are_refused() {
    let metadata = "<dc:title>Attributes</dc:title><dc:creator>Someone</dc:creator>";
    let long_value = package(
        "2.0",
        metadata,
        "",
        &format!(r#"{SPINE}<x v="{}"/>"#, "v".repeat(64 * 1024 + 1)),
    );
    let long_escaped_value = package(
        "2.0",
        metadata,
        "",
        &format!(r#"{SPINE}<x v="{}"/>"#, "&#65;".repeat(60 * 1024)),
    );
    let many: String = (0..257).map(|index| format!(r#" a{index}="1""#)).collect();
    let many_attributes = package("2.0", metadata, "", &format!("{SPINE}<x{many}/>"));

    for opf in [long_value, long_escaped_value, many_attributes] {
        let message = extraction_message(extract(&opf, &[]).await);
        assert!(
            message.contains("exceeds the package parser limits"),
            "{message}"
        );
    }
}

#[tokio::test]
async fn attribute_values_are_measured_after_unescaping() {
    let metadata = "<dc:title>Escaped Attribute</dc:title><dc:creator>Someone</dc:creator>";
    let at_the_limit = package(
        "2.0",
        metadata,
        "",
        &format!(r#"{SPINE}<x v="{}"/>"#, "&lt;".repeat(64 * 1024)),
    );

    let extracted = extract(&at_the_limit, &[]).await.unwrap();

    assert_eq!(extracted.title.as_deref(), Some("Escaped Attribute"));
}

fn parameter_entity_doctype(depth: usize) -> String {
    let mut declarations = format!(r#"<!ENTITY % a0 "{}">"#, "A".repeat(64));
    for level in 1..=depth {
        declarations.push_str(&format!(
            r#"<!ENTITY % a{level} "{}">"#,
            format!("%a{};", level - 1).repeat(10)
        ));
    }
    format!("<!DOCTYPE package [{declarations}]>")
}

#[tokio::test]
async fn parameter_entity_bombs_are_refused_without_expanding_the_internal_subset() {
    for depth in [8, 10, 11] {
        let message =
            extraction_message(extract(&with_doctype(&parameter_entity_doctype(depth)), &[]).await);
        assert!(
            message.contains("'OEBPS/content.opf' declares a DOCTYPE with an internal subset"),
            "{depth}: {message}"
        );
    }
}

fn utf16_with_bom(text: &str, big_endian: bool) -> Vec<u8> {
    let bom: [u8; 2] = if big_endian {
        [0xFE, 0xFF]
    } else {
        [0xFF, 0xFE]
    };
    let units = text.encode_utf16().flat_map(|unit| {
        if big_endian {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        }
    });
    bom.into_iter().chain(units).collect()
}

async fn extract_encoded(opf: &[u8]) -> Result<ExtractedMetadata, DomainError> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer
        .start_file(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    for (name, content) in [
        ("META-INF/container.xml", CONTAINER.as_bytes()),
        ("OEBPS/content.opf", opf),
        ("OEBPS/ch1.xhtml", CHAPTER.as_bytes()),
    ] {
        writer.start_file(name, deflated).unwrap();
        writer.write_all(content).unwrap();
    }
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&writer.finish().unwrap().into_inner())
        .unwrap();
    EpubExtractor::new().extract_from_path(file.path()).await
}

#[tokio::test]
async fn utf8_and_utf16_package_documents_with_a_byte_order_mark_are_read() {
    let opf = package(
        "2.0",
        "<dc:title>Encod\u{e9} \u{1d11e}</dc:title><dc:creator>\u{c9}crivain</dc:creator>",
        "",
        SPINE,
    )
    .replacen(
        r#"<?xml version="1.0"?>"#,
        r#"<?xml version="1.0" encoding="UTF-16"?>"#,
        1,
    );
    let utf8_with_bom = [
        b"\xEF\xBB\xBF".as_slice(),
        opf.replacen("UTF-16", "UTF-8", 1).as_bytes(),
    ]
    .concat();
    for encoded in [
        utf16_with_bom(&opf, false),
        utf16_with_bom(&opf, true),
        utf8_with_bom,
    ] {
        let metadata = extract_encoded(&encoded).await.unwrap();
        assert_eq!(metadata.title.as_deref(), Some("Encod\u{e9} \u{1d11e}"));
        assert_eq!(metadata.contributors[0].name, "\u{c9}crivain");
    }
}

#[tokio::test]
async fn utf16_package_documents_with_an_internal_subset_or_broken_text_are_refused() {
    let bomb = with_doctype(&parameter_entity_doctype(11));
    let message = extraction_message(extract_encoded(&utf16_with_bom(&bomb, false)).await);
    assert!(
        message.contains("declares a DOCTYPE with an internal subset"),
        "{message}"
    );

    let odd_length = [utf16_with_bom(&bomb, true), vec![0x00]].concat();
    let unpaired_surrogate = [
        utf16_with_bom("<package>", false),
        vec![0x00, 0xD8, 0x3C, 0x00],
    ]
    .concat();
    let latin1 = with_doctype("")
        .replace("Doctype Probe", "Caf\u{e9}")
        .replace('\u{e9}', "\u{ff}");
    let latin1_bytes: Vec<u8> = latin1.chars().map(|character| character as u8).collect();
    for encoded in [odd_length, unpaired_surrogate, latin1_bytes] {
        let message = extraction_message(extract_encoded(&encoded).await);
        assert!(
            message.contains("is neither UTF-8 nor UTF-16 with a byte order mark"),
            "{message}"
        );
    }
}

#[tokio::test]
async fn predefined_html_character_entities_and_character_references_are_resolved() {
    let opf = package(
        "2.0",
        r#"<dc:title>Tom &amp; Jerry &#x2014; &lt;&#233;&gt; &quot;&apos; A&nbsp;B &copy;&mdash;&eacute;</dc:title><dc:creator>Fran&ccedil;ois M&uuml;ller</dc:creator><dc:description>&laquo;&hellip;&raquo; &ldquo;x&rdquo; 20&deg; &trade;&reg;</dc:description>"#,
        r#"<item id="x" href="a&amp;b&#46;png" media-type="image/png" properties="cover-image"/><item id="y" href="caf&eacute;.xhtml" media-type="application/xhtml+xml"/>"#,
        SPINE,
    );
    let metadata = extract(&opf, &[("OEBPS/a&b.png", PNG_COVER)])
        .await
        .unwrap();
    assert_eq!(
        metadata.title.as_deref(),
        Some("Tom & Jerry \u{2014} <\u{e9}> \"' A\u{a0}B \u{a9}\u{2014}\u{e9}")
    );
    assert_eq!(metadata.contributors[0].name, "Fran\u{e7}ois M\u{fc}ller");
    assert_eq!(
        metadata.description.as_deref(),
        Some("\u{ab}\u{2026}\u{bb} \u{201c}x\u{201d} 20\u{b0} \u{2122}\u{ae}")
    );
    assert_eq!(
        metadata
            .cover_image
            .expect("the escaped href names the cover")
            .data,
        PNG_COVER
    );

    let metadata_fields = "<dc:title>Entities</dc:title><dc:creator>Someone</dc:creator>";
    let cases = [
        package(
            "2.0",
            "<dc:title>A&notanentity;B</dc:title><dc:creator>Someone</dc:creator>",
            "",
            SPINE,
        ),
        package(
            "2.0",
            "<dc:title>A&NBSP;B</dc:title><dc:creator>Someone</dc:creator>",
            "",
            SPINE,
        ),
        package(
            "2.0",
            metadata_fields,
            "",
            &format!(
                r#"{SPINE}<guide><reference type="x" title="&unknownentity;" href="ch1.xhtml"/></guide>"#
            ),
        ),
        package("2.0", metadata_fields, "", &format!("{SPINE}<x>&#0;</x>")),
    ];
    for opf in cases {
        let message = extraction_message(extract(&opf, &[]).await);
        assert!(
            message.contains("'OEBPS/content.opf' is not well-formed XML"),
            "{message}"
        );
        assert!(message.contains(" at byte "), "{message}");
    }
}

fn single_byte_encoded(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| match character {
            '\u{20ac}' => 0x80,
            '\u{2019}' => 0x92,
            '\u{153}' => 0x9C,
            other => u8::try_from(u32::from(other))
                .expect("the fixture uses only single-byte characters"),
        })
        .collect()
}

fn declared_package(encoding: &str, title: &str) -> String {
    package(
        "2.0",
        &format!("<dc:title>{title}</dc:title><dc:creator>Fran\u{e7}ois</dc:creator>"),
        "",
        SPINE,
    )
    .replacen(
        r#"<?xml version="1.0"?>"#,
        &format!(r#"<?xml version="1.0" encoding="{encoding}"?>"#),
        1,
    )
}

#[tokio::test]
async fn latin1_and_windows_1252_package_documents_are_decoded() {
    let cases = [
        ("ISO-8859-1", "Caf\u{e9} No\u{eb}l \u{e0} \u{c5}"),
        ("latin1", "\u{c9}t\u{e9} \u{f1}and\u{fa}"),
        ("windows-1252", "L\u{2019}\u{153}uvre \u{e0} 5\u{20ac}"),
        ("Windows-1252", "Cr\u{e8}me br\u{fb}l\u{e9}e"),
    ];
    for (encoding, title) in cases {
        let metadata = extract_encoded(&single_byte_encoded(&declared_package(encoding, title)))
            .await
            .unwrap();
        assert_eq!(metadata.title.as_deref(), Some(title), "{encoding}");
        assert_eq!(metadata.contributors[0].name, "Fran\u{e7}ois", "{encoding}");
    }
}

#[tokio::test]
async fn other_declared_encodings_are_refused_with_their_name() {
    for encoding in ["Shift_JIS", "UTF-16", "EBCDIC-US"] {
        let message = extraction_message(
            extract_encoded(declared_package(encoding, "Plain").as_bytes()).await,
        );
        assert!(
            message.contains(&format!(
                "declares the encoding '{encoding}', which is not supported"
            )),
            "{message}"
        );
    }
    let utf8_declared = extract_encoded(declared_package("UTF-8", "D\u{e9}j\u{e0}").as_bytes())
        .await
        .unwrap();
    assert_eq!(utf8_declared.title.as_deref(), Some("D\u{e9}j\u{e0}"));
}

#[tokio::test]
async fn metadata_padded_with_whitespace_or_markup_beyond_its_limit_is_kept() {
    let padded_title = format!("{}Padded Title{}", " ".repeat(1_000), "\n".repeat(1_000));
    let padded_creator = format!("{}Padded Author{}", "\t".repeat(2_000), " ".repeat(2_000));
    let marked_up_description = format!(
        "&lt;div&gt;{}&lt;/div&gt;",
        "&lt;p class=&quot;description&quot; style=&quot;margin:0&quot;&gt;Short note.&lt;/p&gt;   ".repeat(2_500)
    );
    let metadata = format!(
        "<dc:title>{padded_title}</dc:title><dc:creator>{padded_creator}</dc:creator><dc:description>{marked_up_description}</dc:description>"
    );

    let extracted = extract(&package("2.0", &metadata, "", SPINE), &[])
        .await
        .unwrap();

    assert_eq!(extracted.title.as_deref(), Some("Padded Title"));
    assert_eq!(extracted.contributors[0].name, "Padded Author");
    let description = extracted.description.unwrap();
    assert!(description.starts_with("Short note."), "{description}");
    assert!(description.chars().count() <= 65_536);
}
