mod synthetic_pdf;

use domain::{BookFormat, DomainError, FormatExtractor};
use infrastructure::extractors::pdf_extractor::{
    scan_pdf_metadata, ScannedPdfMetadata, PDF_SCAN_BUFFER_BYTES, PDF_SCAN_STRIDE_BYTES,
};
use infrastructure::extractors::PdfExtractor;
use synthetic_pdf::{Part, SyntheticPdf};
use tempfile::tempdir;

#[tokio::test]
async fn test_pdf_extractor_with_literal_strings() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_literal.pdf");

    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Title (The Rust Programming Language) /Author (Steve Klabnik) /Subject (Rust Systems Programming) >>\nendobj\ntrailer\n<< >>\n%%EOF";
    tokio::fs::write(&file_path, pdf_content)
        .await
        .expect("Write test PDF");

    let extractor = PdfExtractor::new();
    assert_eq!(extractor.supported_format(), BookFormat::Pdf);

    let metadata = extractor
        .extract_from_path(&file_path)
        .await
        .expect("Extract metadata");
    assert_eq!(
        metadata.title.as_deref(),
        Some("The Rust Programming Language")
    );
    assert_eq!(metadata.contributors[0].name, "Steve Klabnik");
    assert_eq!(
        metadata.description.as_deref(),
        Some("Rust Systems Programming")
    );
    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn pdf_author_field_is_split_on_semicolons_and_ampersands_but_never_on_commas() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("shared.pdf");
    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Title (Shared) /Author (Hugo, Victor; Ada Lovelace & Grace Hopper) >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.unwrap();

    let metadata = PdfExtractor::new()
        .extract_from_path(&file_path)
        .await
        .unwrap();

    let names: Vec<&str> = metadata
        .contributors
        .iter()
        .map(|contributor| contributor.name.as_str())
        .collect();
    assert_eq!(names, ["Hugo, Victor", "Ada Lovelace", "Grace Hopper"]);
}

#[tokio::test]
async fn test_pdf_extractor_with_utf16be_hex_strings() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_hex.pdf");

    let pdf_content = b"%PDF-1.7\n1 0 obj\n<< /Title <FEFF0043006C00650061006E00200043006F00640065> /Author <FEFF0052006F00620065007200740020004D0061007200740069006E> >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content)
        .await
        .expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor
        .extract_from_path(&file_path)
        .await
        .expect("Extract hex metadata");
    assert_eq!(metadata.title.as_deref(), Some("Clean Code"));
    assert_eq!(metadata.contributors[0].name, "Robert Martin");
}

#[tokio::test]
async fn test_pdf_extractor_with_xmp_metadata() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_xmp.pdf");

    let pdf_content = b"%PDF-1.5\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Design Patterns</rdf:li></rdf:Alt></dc:title>\n<dc:creator><rdf:Seq><rdf:li>Gang of Four</rdf:li></rdf:Seq></dc:creator>\n<dc:description>Elements of Reusable Object-Oriented Software</dc:description>\n</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n%%EOF";
    tokio::fs::write(&file_path, pdf_content)
        .await
        .expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor
        .extract_from_path(&file_path)
        .await
        .expect("Extract XMP metadata");
    assert_eq!(metadata.title.as_deref(), Some("Design Patterns"));
    assert_eq!(metadata.contributors[0].name, "Gang of Four");
    assert_eq!(
        metadata.description.as_deref(),
        Some("Elements of Reusable Object-Oriented Software")
    );
}

#[tokio::test]
async fn test_pdf_extractor_invalid_header_fails() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("fake.pdf");

    let non_pdf_content = b"This is plain text and definitely not a PDF file";
    tokio::fs::write(&file_path, non_pdf_content)
        .await
        .expect("Write fake file");

    let extractor = PdfExtractor::new();
    let result = extractor.extract_from_path(&file_path).await;

    match result {
        Err(DomainError::ExtractionError(msg)) => {
            assert!(
                msg.contains("no '%PDF-' header") && !msg.contains(".pdf"),
                "{msg}"
            );
        }
        other => panic!("Expected ExtractionError, got {other:?}"),
    }
}

#[tokio::test]
async fn test_pdf_extractor_empty_file_fails() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("empty.pdf");

    tokio::fs::write(&file_path, b"")
        .await
        .expect("Write empty file");

    let extractor = PdfExtractor::new();
    let result = extractor.extract_from_path(&file_path).await;

    match result {
        Err(DomainError::ExtractionError(msg)) => {
            assert!(
                msg.contains("no '%PDF-' header") && !msg.contains(".pdf"),
                "{msg}"
            );
        }
        other => panic!("Expected ExtractionError, got {other:?}"),
    }
}

#[tokio::test]
async fn a_pdf_without_embedded_metadata_is_read_without_title_or_author() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("bare.pdf");
    tokio::fs::write(&file_path, b"%PDF-1.4\ntrailer\n<< >>\n%%EOF")
        .await
        .unwrap();

    let metadata = PdfExtractor::new()
        .extract_from_path(&file_path)
        .await
        .unwrap();

    assert_eq!(metadata.title, None);
    assert!(metadata.contributors.is_empty());
}

fn indexed_pdf(objects: &[&str], trailer: &str) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (position, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{object}\nendobj\n", position + 1).into_bytes());
    }
    let table = pdf.len();
    let size = objects.len() + 1;
    pdf.extend(format!("xref\n0 {size}\n0000000000 65535 f \n").into_bytes());
    for offset in offsets {
        pdf.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    pdf.extend(
        format!("trailer\n<< /Size {size} /Root 1 0 R {trailer} >>\nstartxref\n{table}\n%%EOF")
            .into_bytes(),
    );
    pdf
}

async fn extract_outlined(info: &str, trailer: &str) -> domain::ExtractedMetadata {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("outlined.pdf");
    let pdf = indexed_pdf(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Outlines 5 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
            info,
            "<< /Type /Outlines /First 6 0 R /Last 6 0 R /Count 1 >>",
            "<< /Title (Index) /Parent 5 0 R /Dest [3 0 R /Fit] >>",
        ],
        trailer,
    );
    tokio::fs::write(&file_path, pdf).await.unwrap();
    PdfExtractor::new()
        .extract_from_path(&file_path)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_title_comes_from_the_info_dictionary_and_not_from_a_bookmark() {
    let metadata =
        extract_outlined("<< /Title (Dune) /Author (Frank Herbert) >>", "/Info 4 0 R").await;

    assert_eq!(metadata.title.as_deref(), Some("Dune"));
    assert_eq!(metadata.contributors[0].name, "Frank Herbert");
}

#[tokio::test]
async fn a_bookmark_is_never_the_title_of_a_pdf_without_an_info_dictionary() {
    let metadata = extract_outlined("<< /Unused true >>", "").await;

    assert_eq!(metadata.title, None);
}

const HEADER: &[u8] = b"%PDF-1.6\n";

fn scan_with_marker_at(
    offset: u64,
    marker: &[u8],
    trailing_filler: u64,
) -> (ScannedPdfMetadata, SyntheticPdf) {
    let mut source = SyntheticPdf::new(vec![
        Part::Bytes(HEADER.to_vec()),
        Part::Filler(offset - HEADER.len() as u64),
        Part::Bytes(marker.to_vec()),
        Part::Filler(trailing_filler),
    ]);
    let metadata = scan_pdf_metadata(&mut source).expect("scan synthetic pdf");
    (metadata, source)
}

#[test]
fn info_key_split_across_scan_windows_is_found() {
    let stride = PDF_SCAN_STRIDE_BYTES as u64;
    for key_start in [stride - 4, stride - 1, stride, 2 * stride - 3] {
        let (metadata, source) = scan_with_marker_at(
            key_start,
            b"/Title (Straddling Title) /Author (Straddling Author)",
            stride,
        );
        assert_eq!(
            metadata.info.title.as_deref(),
            Some("Straddling Title"),
            "key at {key_start}"
        );
        assert_eq!(
            metadata.info.author.as_deref(),
            Some("Straddling Author"),
            "key at {key_start}"
        );
        assert!(source.largest_read_request <= PDF_SCAN_BUFFER_BYTES);
        assert_eq!(source.bytes_served, source.total_len());
    }
}

#[test]
fn info_value_split_across_scan_windows_is_read_whole() {
    let stride = PDF_SCAN_STRIDE_BYTES as u64;
    let marker = b"/Subject <FEFF0053007000610063006500200053007500620074006900740075006C0065>";
    let (metadata, _) = scan_with_marker_at(stride - 20, marker, 64);
    assert_eq!(
        metadata.info.description.as_deref(),
        Some("Space Subtitule")
    );
}

#[test]
fn xmp_open_tag_split_across_scan_windows_is_found() {
    let stride = PDF_SCAN_STRIDE_BYTES as u64;
    let marker = b"<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Packet Title</rdf:li></rdf:Alt></dc:title><dc:creator>Packet Creator</dc:creator>";
    let (metadata, _) = scan_with_marker_at(stride - 5, marker, stride / 2);
    assert_eq!(metadata.xmp.title.as_deref(), Some("Packet Title"));
    assert_eq!(metadata.xmp.author.as_deref(), Some("Packet Creator"));
}

#[test]
fn later_info_entries_win_and_a_key_inside_its_own_value_is_skipped() {
    let stride = PDF_SCAN_STRIDE_BYTES as u64;
    let mut source = SyntheticPdf::new(vec![
        Part::Bytes(HEADER.to_vec()),
        Part::Bytes(b"<< /Title (First Title) /Author (First Author) >>".to_vec()),
        Part::Filler(2 * stride),
        Part::Bytes(b"<< /Title (Revised /Title (Nested)) >>".to_vec()),
        Part::Filler(stride / 3),
    ]);
    let metadata = scan_pdf_metadata(&mut source).expect("scan synthetic pdf");
    assert_eq!(
        metadata.info.title.as_deref(),
        Some("Revised /Title (Nested)")
    );
    assert_eq!(metadata.info.author.as_deref(), Some("First Author"));
}

#[test]
fn pdf_header_after_the_first_kilobyte_is_rejected() {
    let mut source = SyntheticPdf::new(vec![Part::Filler(2048), Part::Bytes(HEADER.to_vec())]);
    assert!(scan_pdf_metadata(&mut source).is_err());
}
