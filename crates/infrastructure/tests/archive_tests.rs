use domain::DomainError;
use domain::{BookContentReader, FormatExtractor};
use infrastructure::archive::{
    extract_bounded, open_bounded, open_verified_file, ArchiveLimits, DecompressionBudget,
};
use infrastructure::{EpubContentReader, EpubExtractor};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const TIGHT: ArchiveLimits = ArchiveLimits {
    max_entries: 3,
    max_entry_bytes: 1024,
    max_total_bytes: 2048,
};

fn zip_with(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn security_error<T>(outcome: Result<T, DomainError>) -> bool {
    matches!(outcome, Err(DomainError::SecurityError(_)))
}

#[test]
fn rejects_archives_with_too_many_entries() {
    let bytes = zip_with(&[
        ("a", vec![1]),
        ("b", vec![1]),
        ("c", vec![1]),
        ("d", vec![1]),
    ]);
    assert!(security_error(open_bounded(Cursor::new(bytes), TIGHT)));
}

#[test]
fn rejects_entries_declaring_more_than_the_entry_limit() {
    let bytes = zip_with(&[("big.bin", vec![0u8; 4096])]);
    assert!(security_error(open_bounded(Cursor::new(bytes), TIGHT)));
}

#[test]
fn rejects_archives_declaring_more_than_the_total_limit() {
    let bytes = zip_with(&[
        ("a", vec![0u8; 900]),
        ("b", vec![0u8; 900]),
        ("c", vec![0u8; 900]),
    ]);
    assert!(security_error(open_bounded(Cursor::new(bytes), TIGHT)));
}

#[test]
fn budget_counts_real_inflated_bytes_not_declared_sizes() {
    let bytes = zip_with(&[("bomb.txt", vec![b'A'; 64 * 1024])]);
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entry = archive.by_index(0).unwrap();
    let mut budget = DecompressionBudget::new(TIGHT);
    assert!(security_error(budget.read_entry(&mut entry)));
}

#[test]
fn rejects_traversing_entry_names() {
    let bytes = zip_with(&[("../escape.txt", vec![1])]);
    assert!(security_error(open_bounded(Cursor::new(bytes), TIGHT)));
}

#[test]
fn rejects_symbolic_link_entries() {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .add_symlink("link", "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    assert!(security_error(open_bounded(Cursor::new(bytes), TIGHT)));
}

#[test]
fn extracts_valid_archives_inside_the_target_directory() {
    let bytes = zip_with(&[("nested/chapter.xhtml", b"<p>hi</p>".to_vec())]);
    let target = tempfile::tempdir().unwrap();
    let mut archive = open_bounded(Cursor::new(bytes), TIGHT).unwrap();
    let written = extract_bounded(&mut archive, target.path(), TIGHT).unwrap();
    assert_eq!(written, vec![target.path().join("nested/chapter.xhtml")]);
    assert_eq!(std::fs::read(&written[0]).unwrap(), b"<p>hi</p>");
}

fn understate_uncompressed_sizes(mut bytes: Vec<u8>, declared: u32) -> Vec<u8> {
    const LOCAL_HEADER: [u8; 4] = [b'P', b'K', 3, 4];
    const CENTRAL_HEADER: [u8; 4] = [b'P', b'K', 1, 2];
    const LOCAL_UNCOMPRESSED_SIZE_OFFSET: usize = 22;
    const CENTRAL_UNCOMPRESSED_SIZE_OFFSET: usize = 24;
    let signature_offsets: Vec<(usize, [u8; 4])> = bytes
        .windows(4)
        .enumerate()
        .filter_map(|(offset, window)| {
            [LOCAL_HEADER, CENTRAL_HEADER]
                .into_iter()
                .find(|signature| window == signature)
                .map(|signature| (offset, signature))
        })
        .collect();
    for (offset, signature) in signature_offsets {
        let field = offset
            + if signature == LOCAL_HEADER {
                LOCAL_UNCOMPRESSED_SIZE_OFFSET
            } else {
                CENTRAL_UNCOMPRESSED_SIZE_OFFSET
            };
        bytes[field..field + 4].copy_from_slice(&declared.to_le_bytes());
    }
    bytes
}

#[test]
fn lying_size_header_passes_inspection_but_cannot_inflate_past_the_entry_limit() {
    let honest = zip_with(&[("liar.txt", vec![b'A'; 64 * 1024])]);
    let lying = understate_uncompressed_sizes(honest, 10);
    let mut archive = open_bounded(Cursor::new(lying), TIGHT).unwrap();
    assert_eq!(archive.by_index_raw(0).unwrap().size(), 10);
    let target = tempfile::tempdir().unwrap();
    assert!(security_error(extract_bounded(
        &mut archive,
        target.path(),
        TIGHT
    )));
    let inflated = std::fs::metadata(target.path().join("liar.txt"))
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    assert!(inflated <= TIGHT.max_entry_bytes);
}

#[test]
fn lying_size_header_is_caught_by_the_budget_on_direct_reads() {
    let honest = zip_with(&[("liar.txt", vec![b'A'; 64 * 1024])]);
    let lying = understate_uncompressed_sizes(honest, 10);
    let mut archive = ZipArchive::new(Cursor::new(lying)).unwrap();
    let mut entry = archive.by_index(0).unwrap();
    let mut budget = DecompressionBudget::new(TIGHT);
    assert!(security_error(budget.read_entry(&mut entry)));
}

fn lying_epub(bomb_entry: &str) -> tempfile::NamedTempFile {
    let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec();
    let opf = br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Bomb</dc:title><dc:creator>Liar</dc:creator></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#.to_vec();
    let chapter = b"<html><body><p>hi</p></body></html>".to_vec();
    let mut entries = vec![
        ("mimetype", b"application/epub+zip".to_vec()),
        ("META-INF/container.xml", container),
        ("content.opf", opf),
        ("c1.xhtml", chapter),
    ];
    let honest_bomb = vec![b' '; 2 * 1024 * 1024];
    entries.push((bomb_entry, honest_bomb));
    let honest = zip_with(&entries);
    let lying = understate_uncompressed_sizes(honest, 10);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&lying).unwrap();
    file
}

#[test]
fn verified_open_rejects_entries_whose_real_size_differs_from_the_declared_one() {
    let epub = lying_epub("filler.bin");
    assert!(security_error(open_verified_file(
        epub.path(),
        ArchiveLimits::EPUB
    )));
}

#[tokio::test]
async fn epub_metadata_extraction_refuses_a_lying_size_header() {
    let epub = lying_epub("META-INF/container.xml.bak");
    assert!(security_error(
        EpubExtractor::new().extract_from_path(epub.path()).await
    ));
}

#[tokio::test]
async fn epub_reader_refuses_a_lying_size_header() {
    let epub = lying_epub("cover.jpg");
    assert!(security_error(
        EpubContentReader::new()
            .read_chapter(&stored(epub.path()), 0)
            .await
    ));
}

#[test]
fn entry_windows_return_exact_slices_and_still_count_skipped_bytes() {
    let content: Vec<u8> = (0..900u32).map(|i| (i * 7 % 251) as u8).collect();
    let bytes = zip_with(&[("media.bin", content.clone())]);
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();

    let mut slice = Vec::new();
    let mut entry = archive.by_name("media.bin").unwrap();
    let written = DecompressionBudget::new(TIGHT)
        .copy_entry_window(&mut entry, 640, 200, &mut slice)
        .unwrap();
    drop(entry);
    assert_eq!(written, 200);
    assert_eq!(slice, content[640..840]);

    let mut entry = archive.by_name("media.bin").unwrap();
    let mut budget = DecompressionBudget::new(ArchiveLimits {
        max_total_bytes: 500,
        ..TIGHT
    });
    let mut sink = Vec::new();
    assert!(security_error(
        budget.copy_entry_window(&mut entry, 600, 10, &mut sink)
    ));
    assert!(sink.is_empty());
}

fn stored(path: &std::path::Path) -> domain::StoredEpub {
    domain::StoredEpub {
        file_id: uuid::Uuid::new_v4(),
        content_digest: None,
        local_path: path.to_path_buf(),
    }
}
