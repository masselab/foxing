use super::reader_fixtures::epub_with_extra;
use zip::CompressionMethod;

fn package_document(prolog: &str, root_attributes: &str, title: &str, body_extra: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>{prolog}<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"{root_attributes}><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Hostile Author</dc:creator><dc:identifier id="id">hostile</dc:identifier></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="ch1"/></spine>{body_extra}</package>"#
    )
}

fn epub_with_package(opf: &str) -> Vec<u8> {
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        opf.as_bytes(),
    )])
}

fn entity_declaration(entity_chars: usize) -> String {
    format!(
        r#"<!DOCTYPE package [<!ENTITY e "{}">]>"#,
        "A".repeat(entity_chars)
    )
}

pub fn text_entity_epub(entity_chars: usize, references: usize) -> Vec<u8> {
    let title = format!("Text Entity{}", "&e;".repeat(references));
    epub_with_package(&package_document(
        &entity_declaration(entity_chars),
        "",
        &title,
        "",
    ))
}

pub fn attribute_entity_epub(entity_chars: usize, references: usize, attributes: usize) -> Vec<u8> {
    let expanded: String = (0..attributes)
        .map(|index| format!(r#" a{index}="{}""#, "&e;".repeat(references)))
        .collect();
    let body_extra = format!("<x{expanded}/>");
    epub_with_package(&package_document(
        &entity_declaration(entity_chars),
        "",
        "Attribute Entity",
        &body_extra,
    ))
}

pub fn namespace_epub(namespaces: usize, elements: usize) -> Vec<u8> {
    let declarations: String = (0..namespaces)
        .map(|index| format!(r#" xmlns:n{index}="u:{index}""#))
        .collect();
    let body_extra = format!("<x>{}</x>", "<a/>".repeat(elements));
    epub_with_package(&package_document(
        "",
        &declarations,
        "Namespace Probe",
        &body_extra,
    ))
}

pub fn container_doctype_epub() -> Vec<u8> {
    let container = r#"<?xml version="1.0"?><!DOCTYPE container [<!ENTITY p "OEBPS/content.opf">]><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="&p;" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    epub_with_extra(&[(
        "META-INF/container.xml",
        CompressionMethod::Deflated,
        container.as_bytes(),
    )])
}

pub fn external_doctype_epub(doctype: &str) -> Vec<u8> {
    epub_with_package(&package_document(doctype, "", "External Doctype", ""))
}

pub fn parameter_entity_epub(depth: usize) -> Vec<u8> {
    let mut declarations = format!(r#"<!ENTITY % a0 "{}">"#, "A".repeat(64));
    for level in 1..=depth {
        declarations.push_str(&format!(
            r#"<!ENTITY % a{level} "{}">"#,
            format!("%a{};", level - 1).repeat(10)
        ));
    }
    let doctype = format!("<!DOCTYPE package [{declarations}]>");
    epub_with_package(&package_document(&doctype, "", "Parameter Entity", ""))
}

pub fn utf16_package_epub(title: &str) -> Vec<u8> {
    let opf = package_document("", "", title, "").replacen(
        r#"<?xml version="1.0"?>"#,
        r#"<?xml version="1.0" encoding="UTF-16"?>"#,
        1,
    );
    let encoded: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(opf.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    epub_with_extra(&[("OEBPS/content.opf", CompressionMethod::Deflated, &encoded)])
}

pub fn described_epub(title: &str, description: &str) -> Vec<u8> {
    let opf = package_document("", "", title, "").replacen(
        "<dc:creator>",
        &format!("<dc:description>{description}</dc:description><dc:creator>"),
        1,
    );
    epub_with_package(&opf)
}

pub fn entity_filled_epub(document_bytes: usize) -> Vec<u8> {
    let empty = package_document("", "", "Entity Filled", "");
    let references = (document_bytes - empty.len() - "<dc:description></dc:description>".len())
        / "&nbsp;x".len();
    described_epub("Entity Filled", &"&nbsp;x".repeat(references))
}

pub fn single_byte_package_epub(encoding: &str, title: &str) -> Vec<u8> {
    let opf = package_document("", "", title, "").replacen(
        r#"<?xml version="1.0"?>"#,
        &format!(r#"<?xml version="1.0" encoding="{encoding}"?>"#),
        1,
    );
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &windows_1252_bytes(&opf),
    )])
}

fn windows_1252_bytes(text: &str) -> Vec<u8> {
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

pub fn windows_1252_overlong_field_then_broken_epub(element: &str, euro_signs: usize) -> Vec<u8> {
    let overlong = format!(
        "<dc:{element}>{}&undeclared;</dc:{element}>",
        "\u{20ac}".repeat(euro_signs)
    );
    let opf = package_document("", "", "Overlong Field", "")
        .replacen(
            r#"<?xml version="1.0"?>"#,
            r#"<?xml version="1.0" encoding="windows-1252"?>"#,
            1,
        )
        .replacen("<dc:title>", &format!("{overlong}<dc:title>"), 1);
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &windows_1252_bytes(&opf),
    )])
}

pub fn calibre_custom_column_epub(title: &str, note_paragraphs: usize) -> Vec<u8> {
    let escaped_json = format!(
        "{{&quot;#notes&quot;: {{&quot;#value#&quot;: &quot;{}&quot;, &quot;datatype&quot;: &quot;comments&quot;}}}}",
        "&lt;p&gt;note text here&lt;/p&gt;".repeat(note_paragraphs)
    );
    let custom_column =
        format!(r#"<meta name="calibre:user_metadata:#notes" content="{escaped_json}"/>"#);
    let opf = package_document("", "", title, "").replacen(
        "</metadata>",
        &format!("{custom_column}</metadata>"),
        1,
    );
    epub_with_package(&opf)
}

pub fn windows_1252_title_filled_epub(document_bytes: usize) -> Vec<u8> {
    let empty = package_document("", "", "", "").replacen(
        r#"<?xml version="1.0"?>"#,
        r#"<?xml version="1.0" encoding="windows-1252"?>"#,
        1,
    );
    let title = "\u{20ac}".repeat(document_bytes - empty.len());
    let opf = empty.replacen(
        "<dc:title></dc:title>",
        &format!("<dc:title>{title}</dc:title>"),
        1,
    );
    epub_with_extra(&[(
        "OEBPS/content.opf",
        CompressionMethod::Deflated,
        &windows_1252_bytes(&opf),
    )])
}
