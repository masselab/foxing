use domain::{BookCompressor, BookContentReader};
use infrastructure::compressor::EpubCompressor;
use infrastructure::reader::EpubContentReader;
use std::fs::File;
use std::io::Write;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn create_test_epub(file_path: &std::path::Path) {
    let file = File::create(file_path).unwrap();
    let mut zip = ZipWriter::new(file);

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\"?>\n\
        <container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
            <rootfiles>\n\
                <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n\
            </rootfiles>\n\
        </container>",
    )
    .unwrap();

    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <package xmlns=\"http://www.idpf.org/2007/opf\" unique-identifier=\"BookId\" version=\"2.0\">\n\
            <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
                <dc:title>Test Livre</dc:title>\n\
                <dc:creator>Test Auteur</dc:creator>\n\
                <dc:language>fr</dc:language>\n\
            </metadata>\n\
            <manifest>\n\
                <item id=\"chapter1\" href=\"chapter1.xhtml\" media-type=\"application/xhtml+xml\"/>\n\
            </manifest>\n\
            <spine>\n\
                <itemref idref=\"chapter1\"/>\n\
            </spine>\n\
        </package>",
    )
    .unwrap();

    zip.start_file("OEBPS/chapter1.xhtml", stored).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
        <!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">\n\
        <html xmlns=\"http://www.w3.org/1999/xhtml\">\n\
        <head><title>Chapitre 1</title></head>\n\
        <body><h1>Premier Chapitre</h1><p>Ceci est le texte d'exemple pour le lecteur d'ebooks integre.</p></body>\n\
        </html>",
    )
    .unwrap();

    zip.finish().unwrap();
}

#[tokio::test]
async fn test_epub_content_reader_reads_chapter() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("book.epub");
    create_test_epub(&epub_path);

    let reader = EpubContentReader::new();
    let chapter = reader.read_chapter(&stored(&epub_path), 0).await.unwrap();

    assert_eq!(chapter.page_index, 0);
    assert_eq!(chapter.total_pages, 1);
    assert!(chapter.html_content.contains("Premier Chapitre"));
    assert!(chapter.html_content.contains("lecteur d'ebooks integre"));
}

#[tokio::test]
async fn test_epub_compressor_compresses_epub() {
    let dir = tempdir().unwrap();
    let epub_path = dir.path().join("uncompressed.epub");
    create_test_epub(&epub_path);

    let original_bytes = std::fs::read(&epub_path).unwrap();
    let copy_path = dir.path().join("work/compressed.epub");

    let compressor = EpubCompressor::new();
    let new_size = compressor
        .write_compressed_copy(&epub_path, &copy_path)
        .await
        .unwrap();

    assert!(new_size > 0);
    assert_eq!(new_size, std::fs::metadata(&copy_path).unwrap().len());
    assert_eq!(
        std::fs::read(&epub_path).unwrap(),
        original_bytes,
        "the source must stay untouched"
    );

    let reader = EpubContentReader::new();
    let chapter = reader.read_chapter(&stored(&copy_path), 0).await.unwrap();
    assert!(chapter.html_content.contains("Premier Chapitre"));
}

fn stored(path: &std::path::Path) -> domain::StoredEpub {
    domain::StoredEpub {
        file_id: uuid::Uuid::new_v4(),
        content_digest: None,
        local_path: path.to_path_buf(),
    }
}
