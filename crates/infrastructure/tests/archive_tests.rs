use domain::DomainError;
use infrastructure::archive::{extract_bounded, open_bounded, ArchiveLimits, DecompressionBudget};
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
