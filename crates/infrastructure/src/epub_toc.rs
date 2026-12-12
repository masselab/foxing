use crate::epub_package::{
    attribute, read_package_document, resolve_archive_href, ArchiveHref, EpubPackage,
    PackageAttribute, PackageEvent, PackageReader,
};
use domain::{
    toc_title, DomainError, TocEntry, MAX_TOC_DEPTH, MAX_TOC_ENTRIES, MAX_TOC_TITLE_CHARS,
};
use std::collections::HashMap;
use std::io::{Read, Seek};
use zip::ZipArchive;

const MAX_CAPTURED_LABEL_BYTES: usize = 8 * MAX_TOC_TITLE_CHARS;

type TocParser = fn(PackageReader<'_>) -> Result<Vec<PendingEntry>, DomainError>;

struct PendingEntry {
    label: String,
    depth: usize,
    href: Option<String>,
}

impl PendingEntry {
    fn new(depth: usize) -> Self {
        Self {
            label: String::new(),
            depth,
            href: None,
        }
    }

    fn append(&mut self, text: &str) {
        if self.label.len() + text.len() <= MAX_CAPTURED_LABEL_BYTES {
            self.label.push_str(text);
        }
    }
}

pub(crate) fn read_table_of_contents<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    package: &EpubPackage,
) -> Vec<TocEntry> {
    let sources: [(Option<&str>, TocParser); 2] = [
        (package.navigation_document(), navigation_entries),
        (package.ncx_document(), ncx_entries),
    ];
    for (document, parse) in sources {
        let Some(document) = document else {
            continue;
        };
        match read_package_document(archive, document, parse).and_then(|parsed| parsed) {
            Ok(pending) => {
                let entries = resolved_entries(pending, document, package);
                if !entries.is_empty() {
                    return entries;
                }
            }
            Err(error) => {
                tracing::warn!(document, %error, "Ignoring an unreadable EPUB table of contents");
            }
        }
    }
    Vec::new()
}

fn is_toc_nav(attributes: &[PackageAttribute]) -> bool {
    let typed_toc = attribute(attributes, "type")
        .is_some_and(|types| types.split_ascii_whitespace().any(|kind| kind == "toc"));
    typed_toc || attribute(attributes, "role").as_deref() == Some("doc-toc")
}

fn navigation_entries(mut nav: PackageReader<'_>) -> Result<Vec<PendingEntry>, DomainError> {
    let mut entries = Vec::new();
    let mut toc_depth = None;
    let mut list_depth = 0_usize;
    let mut label: Option<(usize, PendingEntry)> = None;
    while let Some(event) = nav.next_event()? {
        match event {
            PackageEvent::Start {
                depth,
                local_name,
                attributes,
                ..
            } => match (toc_depth, local_name.as_str()) {
                (None, "nav") if is_toc_nav(&attributes) => toc_depth = Some(depth),
                (None, _) => {}
                (Some(_), "ol") => list_depth += 1,
                (Some(_), "a" | "span") if list_depth > 0 => match label.as_mut() {
                    Some((_, entry)) => {
                        if entry.href.is_none() {
                            entry.href = attribute(&attributes, "href");
                        }
                    }
                    None => {
                        let mut entry = PendingEntry::new(list_depth - 1);
                        entry.href = attribute(&attributes, "href");
                        label = Some((depth, entry));
                    }
                },
                (Some(_), _) => {}
            },
            PackageEvent::Text(text) => {
                if let Some((_, entry)) = label.as_mut() {
                    entry.append(&text);
                }
            }
            PackageEvent::End { depth, local_name } => {
                if let Some((_, entry)) = label.take_if(|(start, _)| *start == depth) {
                    entries.push(entry);
                    if entries.len() == MAX_TOC_ENTRIES {
                        break;
                    }
                }
                if toc_depth == Some(depth) {
                    break;
                }
                if toc_depth.is_some() && local_name == "ol" {
                    list_depth = list_depth.saturating_sub(1);
                }
            }
        }
    }
    Ok(entries)
}

fn ncx_entries(mut ncx: PackageReader<'_>) -> Result<Vec<PendingEntry>, DomainError> {
    let mut entries: Vec<PendingEntry> = Vec::new();
    let mut open_points: Vec<usize> = Vec::new();
    let mut in_nav_map = false;
    let mut label_depth = None;
    while let Some(event) = ncx.next_event()? {
        match event {
            PackageEvent::Start {
                depth,
                local_name,
                attributes,
                ..
            } => match local_name.as_str() {
                "navMap" => in_nav_map = true,
                "navPoint" if in_nav_map => {
                    if entries.len() == MAX_TOC_ENTRIES {
                        break;
                    }
                    open_points.push(entries.len());
                    entries.push(PendingEntry::new(open_points.len() - 1));
                }
                "text" if label_depth.is_none() && !open_points.is_empty() => {
                    label_depth = Some(depth);
                }
                "content" => {
                    let current = open_points.last().and_then(|index| entries.get_mut(*index));
                    if let Some(entry) = current.filter(|entry| entry.href.is_none()) {
                        entry.href = attribute(&attributes, "src");
                    }
                }
                _ => {}
            },
            PackageEvent::Text(text) => {
                let current = open_points.last().and_then(|index| entries.get_mut(*index));
                if let Some(entry) = current.filter(|_| label_depth.is_some()) {
                    entry.append(&text);
                }
            }
            PackageEvent::End { depth, local_name } => {
                if label_depth == Some(depth) {
                    label_depth = None;
                }
                match local_name.as_str() {
                    "navPoint" => {
                        open_points.pop();
                    }
                    "navMap" => break,
                    _ => {}
                }
            }
        }
    }
    Ok(entries)
}

struct Target {
    position: usize,
    anchor: Option<String>,
}

fn resolve_target(href: &str, document: &str, spine: &HashMap<&str, usize>) -> Option<Target> {
    let (path, fragment) = match href.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (href, None),
    };
    let base = document
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let entry = if path.is_empty() {
        document.to_string()
    } else {
        match resolve_archive_href(base, path, document).ok()? {
            ArchiveHref::Entry(entry) => entry,
            ArchiveHref::Remote => return None,
        }
    };
    Some(Target {
        position: *spine.get(entry.as_str())?,
        anchor: fragment
            .filter(|fragment| !fragment.is_empty())
            .map(str::to_string),
    })
}

fn resolved_entries(
    pending: Vec<PendingEntry>,
    document: &str,
    package: &EpubPackage,
) -> Vec<TocEntry> {
    let spine: HashMap<&str, usize> = (0..package.chapter_count())
        .rev()
        .filter_map(|index| package.chapter_path(index).map(|path| (path, index)))
        .collect();
    let targets: Vec<Option<Target>> = pending
        .iter()
        .map(|entry| {
            entry
                .href
                .as_deref()
                .and_then(|href| resolve_target(href, document, &spine))
        })
        .collect();
    let mut entries = Vec::with_capacity(pending.len());
    for (index, entry) in pending.into_iter().enumerate() {
        let Some(title) = toc_title(&entry.label) else {
            continue;
        };
        let (position, anchor) = match &targets[index] {
            Some(own) => (own.position, own.anchor.clone()),
            None => match targets[index..].iter().flatten().next() {
                Some(first_child) => (first_child.position, None),
                None => continue,
            },
        };
        entries.push(TocEntry {
            title,
            depth: entry.depth.min(usize::from(MAX_TOC_DEPTH)) as u8,
            position,
            anchor,
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::epub_package::read_package;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    const CONTAINER: &str = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    const CHAPTER: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c</title></head><body><p>x</p></body></html>"#;

    fn opf(manifest: &str, spine_attributes: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:toc</dc:identifier><dc:title>T</dc:title></metadata><manifest><item id="c1" href="text/one.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="text/two%20b.xhtml" media-type="application/xhtml+xml"/>{manifest}</manifest><spine{spine_attributes}><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#
        )
    }

    fn contents_of(entries: &[(&str, &str)]) -> Vec<TocEntry> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let files = [
            ("META-INF/container.xml", CONTAINER),
            ("OEBPS/text/one.xhtml", CHAPTER),
            ("OEBPS/text/two b.xhtml", CHAPTER),
        ];
        for (name, content) in files.iter().chain(entries) {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let mut archive =
            ZipArchive::new(Cursor::new(writer.finish().unwrap().into_inner())).unwrap();
        let package = read_package(&mut archive).unwrap();
        read_table_of_contents(&mut archive, &package)
    }

    fn entry(title: &str, depth: u8, position: usize, anchor: Option<&str>) -> TocEntry {
        TocEntry {
            title: title.to_string(),
            depth,
            position,
            anchor: anchor.map(str::to_string),
        }
    }

    const NAV: &str = r##"<?xml version="1.0" encoding="utf-8"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="landmarks"><ol><li><a href="text/one.xhtml">Cover</a></li></ol></nav><nav epub:type="toc"><h1>Contents</h1><ol><li><a href="text/one.xhtml">  Chapter
        <em>One</em> </a><ol><li><a href="text/one.xhtml#s1">Section&nbsp;1.1</a></li></ol></li><li><span>Part II</span><ol><li><a href="text/two%20b.xhtml#start">Chapter Two</a></li></ol></li><li><a href="https://example.com/">Elsewhere</a></li></ol></nav></body></html>"##;

    #[test]
    fn the_epub3_navigation_document_gives_nested_entries_mapped_to_the_spine() {
        let manifest = r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#;
        let contents = contents_of(&[
            ("OEBPS/content.opf", &opf(manifest, "")),
            ("OEBPS/nav.xhtml", NAV),
        ]);

        assert_eq!(
            contents,
            vec![
                entry("Chapter One", 0, 0, None),
                entry("Section 1.1", 1, 0, Some("s1")),
                entry("Part II", 0, 1, None),
                entry("Chapter Two", 1, 1, Some("start")),
            ]
        );
    }

    const NCX: &str = r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>Book</text></docTitle><navMap><navPoint id="p1" playOrder="1"><navLabel><text>First</text></navLabel><content src="text/one.xhtml"/><navPoint id="p2" playOrder="2"><navLabel><text>Inner</text></navLabel><content src="text/two%20b.xhtml#deep"/></navPoint></navPoint></navMap></ncx>"#;

    #[test]
    fn an_epub2_ncx_named_by_the_spine_is_read_when_there_is_no_navigation_document() {
        let manifest = r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#;
        let contents = contents_of(&[
            ("OEBPS/content.opf", &opf(manifest, r#" toc="ncx""#)),
            ("OEBPS/toc.ncx", NCX),
        ]);

        assert_eq!(
            contents,
            vec![
                entry("First", 0, 0, None),
                entry("Inner", 1, 1, Some("deep"))
            ]
        );
    }

    #[test]
    fn a_broken_navigation_document_falls_back_to_the_ncx() {
        let manifest = r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#;
        let contents = contents_of(&[
            ("OEBPS/content.opf", &opf(manifest, "")),
            ("OEBPS/nav.xhtml", "<html><body><nav epub:type=\"toc\"><ol>"),
            ("OEBPS/toc.ncx", NCX),
        ]);

        assert_eq!(contents.len(), 2);
        assert_eq!(contents[0].title, "First");
    }

    #[test]
    fn a_book_without_any_table_of_contents_has_no_entries() {
        let contents = contents_of(&[("OEBPS/content.opf", &opf("", ""))]);

        assert!(contents.is_empty());
    }
}
