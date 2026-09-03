use domain::{BookFormat, DomainError, FormatExtractor};
use infrastructure::extractors::PdfExtractor;
use tempfile::tempdir;
use uuid::Uuid;

#[tokio::test]
async fn test_pdf_extractor_with_literal_strings() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_literal.pdf");

    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Title (The Rust Programming Language) /Author (Steve Klabnik) /Subject (Rust Systems Programming) >>\nendobj\ntrailer\n<< >>\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    assert_eq!(extractor.supported_format(), BookFormat::Pdf);

    let metadata = extractor.extract_from_path(&file_path).await.expect("Extract metadata");
    assert_eq!(metadata.title, "The Rust Programming Language");
    assert_eq!(metadata.author, "Steve Klabnik");
    assert_eq!(metadata.description.as_deref(), Some("Rust Systems Programming"));
    assert!(metadata.cover_image.is_none());
}

#[tokio::test]
async fn test_pdf_extractor_with_utf16be_hex_strings() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_hex.pdf");

    let pdf_content = b"%PDF-1.7\n1 0 obj\n<< /Title <FEFF0043006C00650061006E00200043006F00640065> /Author <FEFF0052006F00620065007200740020004D0061007200740069006E> >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor.extract_from_path(&file_path).await.expect("Extract hex metadata");
    assert_eq!(metadata.title, "Clean Code");
    assert_eq!(metadata.author, "Robert Martin");
}

#[tokio::test]
async fn test_pdf_extractor_with_xmp_metadata() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("test_xmp.pdf");

    let pdf_content = b"%PDF-1.5\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Design Patterns</rdf:li></rdf:Alt></dc:title>\n<dc:creator><rdf:Seq><rdf:li>Gang of Four</rdf:li></rdf:Seq></dc:creator>\n<dc:description>Elements of Reusable Object-Oriented Software</dc:description>\n</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor.extract_from_path(&file_path).await.expect("Extract XMP metadata");
    assert_eq!(metadata.title, "Design Patterns");
    assert_eq!(metadata.author, "Gang of Four");
    assert_eq!(
        metadata.description.as_deref(),
        Some("Elements of Reusable Object-Oriented Software")
    );
}

#[tokio::test]
async fn test_pdf_extractor_fallback_to_filename() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("Arthur Conan Doyle - A Study in Scarlet.pdf");

    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor.extract_from_path(&file_path).await.expect("Extract from filename");
    assert_eq!(metadata.title, "A Study in Scarlet");
    assert_eq!(metadata.author, "Arthur Conan Doyle");
}

#[tokio::test]
async fn test_pdf_extractor_fallback_with_uuid_prefix() {
    let dir = tempdir().expect("Create temp dir");
    let uuid_prefix = Uuid::new_v4();
    let filename = format!("{uuid_prefix}_Leo Tolstoy - War and Peace.pdf");
    let file_path = dir.path().join(filename);

    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let metadata = extractor.extract_from_path(&file_path).await.expect("Extract from UUID prefixed filename");
    assert_eq!(metadata.title, "War and Peace");
    assert_eq!(metadata.author, "Leo Tolstoy");
}

#[tokio::test]
async fn test_pdf_extractor_invalid_header_fails() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("fake.pdf");

    let non_pdf_content = b"This is plain text and definitely not a PDF file";
    tokio::fs::write(&file_path, non_pdf_content).await.expect("Write fake file");

    let extractor = PdfExtractor::new();
    let result = extractor.extract_from_path(&file_path).await;

    match result {
        Err(DomainError::ExtractionError(msg)) => {
            assert!(msg.contains("missing '%PDF-' header"));
        }
        other => panic!("Expected ExtractionError, got {other:?}"),
    }
}

#[tokio::test]
async fn test_pdf_extractor_empty_file_fails() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("empty.pdf");

    tokio::fs::write(&file_path, b"").await.expect("Write empty file");

    let extractor = PdfExtractor::new();
    let result = extractor.extract_from_path(&file_path).await;

    match result {
        Err(DomainError::ExtractionError(msg)) => {
            assert!(msg.contains("missing '%PDF-' header"));
        }
        other => panic!("Expected ExtractionError, got {other:?}"),
    }
}

#[tokio::test]
async fn test_pdf_extractor_missing_metadata_and_invalid_filename_fails() {
    let dir = tempdir().expect("Create temp dir");
    let file_path = dir.path().join("unnamed_document.pdf");

    let pdf_content = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF";
    tokio::fs::write(&file_path, pdf_content).await.expect("Write test PDF");

    let extractor = PdfExtractor::new();
    let result = extractor.extract_from_path(&file_path).await;

    match result {
        Err(DomainError::ExtractionError(msg)) => {
            assert!(msg.contains("missing title or author"));
        }
        other => panic!("Expected ExtractionError, got {other:?}"),
    }
}
