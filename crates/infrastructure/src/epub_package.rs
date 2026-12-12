use crate::archive::{open_verified_file, ArchiveLimits};
use crate::extractors::registry::unusable_metadata;
use domain::{
    ensure_package_document_fits, longer_than_limit, ContributorRole, DomainError,
    ExtractedContributor, ExtractedSeries, MAX_AUTHOR_BYLINE_CHARS, MAX_BOOK_DESCRIPTION_CHARS,
    MAX_BOOK_TITLE_CHARS, MAX_CONTRIBUTORS_PER_BOOK, MAX_IDENTIFIERS_PER_BOOK,
    MAX_IDENTIFIER_VALUE_CHARS, MAX_LANGUAGES_PER_BOOK, MAX_PACKAGE_DOCUMENT_BYTES,
    MAX_PUBLISHER_CHARS, MAX_SERIES_NAME_CHARS, MAX_TAGS_PER_BOOK, MAX_TAG_CHARS,
};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::name::{NamespaceError, ResolveResult};
use quick_xml::{NsReader, XmlVersion};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use zip::ZipArchive;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const DUBLIN_CORE_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";
const MAX_PACKAGE_ELEMENT_DEPTH: usize = 64;
const MAX_NAMESPACES_IN_SCOPE: usize = 32;
const RESERVED_XML_NAMESPACE_BINDINGS: usize = 2;
const MAX_ATTRIBUTES_PER_ELEMENT: usize = 256;
const MAX_ATTRIBUTE_VALUE_BYTES: usize = 64 * 1024;
const MAX_ESCAPED_ATTRIBUTE_VALUE_BYTES: usize = 4 * MAX_ATTRIBUTE_VALUE_BYTES;
const MAX_XML_NAME_BYTES: usize = 1024;
const METADATA_CAPTURE_SLACK: usize = 4;

struct ManifestItem {
    path: String,
    media_type: String,
}

impl ManifestItem {
    fn is_document(&self) -> bool {
        is_document_media_type(&self.media_type)
    }
}

pub struct EpubCover<'a> {
    pub path: &'a str,
    pub media_type: &'a str,
}

#[derive(Default)]
struct PackageMetadata {
    title: Option<String>,
    title_id: Option<String>,
    calibre_title_sort: Option<String>,
    languages: Vec<String>,
    publisher: Option<String>,
    dates: Vec<(Option<String>, String)>,
    identifiers: Vec<(Option<String>, String)>,
    creators: Vec<PackageCreator>,
    refinements: Vec<Refinement>,
    subjects: Vec<String>,
    collections: Vec<(Option<String>, String)>,
    calibre_series: Option<String>,
    calibre_series_index: Option<String>,
    description: Option<String>,
    cover_id: Option<String>,
}

struct PackageCreator {
    id: Option<String>,
    name: String,
    role: Option<String>,
    file_as: Option<String>,
    is_contributor: bool,
}

struct Refinement {
    target: String,
    property: String,
    value: String,
}

impl PackageMetadata {
    fn record_calibre_meta(&mut self, attributes: &[PackageAttribute]) {
        let slot = match attribute(attributes, "name").as_deref() {
            Some("calibre:title_sort") => &mut self.calibre_title_sort,
            Some("calibre:series") => &mut self.calibre_series,
            Some("calibre:series_index") => &mut self.calibre_series_index,
            _ => return,
        };
        if slot.is_none() {
            *slot = attribute(attributes, "content");
        }
    }

    fn refined_id(&self, id: Option<&str>, property: &str) -> Option<&str> {
        let id = id?;
        self.refinements
            .iter()
            .find(|refinement| refinement.target == id && refinement.property == property)
            .map(|refinement| refinement.value.as_str())
    }

    fn refined(&self, creator: &PackageCreator, property: &str) -> Option<&str> {
        let id = creator.id.as_deref()?;
        self.refinements
            .iter()
            .find(|refinement| refinement.target == id && refinement.property == property)
            .map(|refinement| refinement.value.as_str())
    }
}

pub struct EpubPackage {
    metadata: PackageMetadata,
    manifest: HashMap<String, ManifestItem>,
    cover_image_id: Option<String>,
    spine: Vec<String>,
}

impl EpubPackage {
    pub fn title(&self) -> Option<&str> {
        self.metadata.title.as_deref()
    }

    pub fn title_sort(&self) -> Option<String> {
        let metadata = &self.metadata;
        metadata
            .refined_id(metadata.title_id.as_deref(), "file-as")
            .or(metadata.calibre_title_sort.as_deref())
            .map(str::trim)
            .filter(|sort| !sort.is_empty())
            .map(str::to_string)
    }

    pub fn languages(&self) -> Vec<String> {
        non_blank(&self.metadata.languages)
    }

    pub fn publisher(&self) -> Option<String> {
        self.metadata
            .publisher
            .as_deref()
            .map(str::trim)
            .filter(|publisher| !publisher.is_empty())
            .map(str::to_string)
    }

    pub fn published(&self) -> Option<String> {
        let dates = &self.metadata.dates;
        dates
            .iter()
            .find(|(event, _)| event.as_deref() == Some("publication"))
            .or_else(|| dates.iter().find(|(event, _)| event.is_none()))
            .map(|(_, date)| date.trim().to_string())
            .filter(|date| !date.is_empty())
    }

    pub fn identifiers(&self) -> Vec<(String, String)> {
        self.metadata
            .identifiers
            .iter()
            .filter_map(|(scheme, value)| {
                let value = value.trim();
                let (urn_scheme, urn_value) = value
                    .strip_prefix("urn:")
                    .and_then(|rest| rest.split_once(':'))
                    .unzip();
                let scheme = scheme.as_deref().or(urn_scheme)?.trim().to_lowercase();
                let value = urn_value.unwrap_or(value).trim();
                (!scheme.is_empty() && !value.is_empty()).then(|| (scheme, value.to_string()))
            })
            .collect()
    }

    pub fn subjects(&self) -> Vec<String> {
        non_blank(&self.metadata.subjects)
    }

    pub fn series(&self) -> Option<ExtractedSeries> {
        let metadata = &self.metadata;
        let collection = metadata.collections.iter().find(|(id, name)| {
            !name.trim().is_empty()
                && metadata
                    .refined_id(id.as_deref(), "collection-type")
                    .is_none_or(|kind| kind.trim() == "series")
        });
        let (name, position) = match collection {
            Some((id, name)) => (
                name.trim().to_string(),
                metadata.refined_id(id.as_deref(), "group-position"),
            ),
            None => (
                metadata.calibre_series.as_deref()?.trim().to_string(),
                metadata.calibre_series_index.as_deref(),
            ),
        };
        if name.is_empty() {
            return None;
        }
        Some(ExtractedSeries {
            name,
            index: position.and_then(|raw| raw.trim().parse::<f64>().ok()),
        })
    }

    pub fn contributors(&self) -> Vec<ExtractedContributor> {
        self.metadata
            .creators
            .iter()
            .filter(|creator| !creator.name.trim().is_empty())
            .map(|creator| {
                let role = creator
                    .role
                    .as_deref()
                    .or_else(|| self.metadata.refined(creator, "role"))
                    .map(ContributorRole::from_marc_relator)
                    .unwrap_or(if creator.is_contributor {
                        ContributorRole::Contributor
                    } else {
                        ContributorRole::Author
                    });
                let sort_name = creator
                    .file_as
                    .as_deref()
                    .or_else(|| self.metadata.refined(creator, "file-as"))
                    .map(str::trim)
                    .filter(|sort| !sort.is_empty())
                    .map(str::to_string);
                ExtractedContributor {
                    name: creator.name.trim().to_string(),
                    sort_name,
                    role,
                }
            })
            .collect()
    }

    pub fn description(&self) -> Option<&str> {
        self.metadata.description.as_deref()
    }

    pub fn cover(&self) -> Option<EpubCover<'_>> {
        let cover_id = self
            .cover_image_id
            .as_ref()
            .or(self.metadata.cover_id.as_ref())?;
        self.manifest.get(cover_id).map(|item| EpubCover {
            path: &item.path,
            media_type: &item.media_type,
        })
    }

    pub fn chapter_count(&self) -> usize {
        self.spine.len()
    }

    pub fn chapter_path(&self, index: usize) -> Option<&str> {
        let idref = self.spine.get(index)?;
        self.manifest.get(idref).map(|item| item.path.as_str())
    }

    pub fn media_type_of(&self, entry_name: &str) -> Option<&str> {
        self.manifest
            .values()
            .find(|item| item.path == entry_name)
            .map(|item| item.media_type.as_str())
    }

    pub fn manifest_media_types(&self) -> impl Iterator<Item = (&str, &str)> {
        self.manifest
            .values()
            .map(|item| (item.path.as_str(), item.media_type.as_str()))
    }

    pub fn document_paths(&self) -> BTreeSet<String> {
        let manifest_documents = self.manifest.values().filter(|item| item.is_document());
        let spine_documents = self
            .spine
            .iter()
            .filter_map(|idref| self.manifest.get(idref));
        manifest_documents
            .chain(spine_documents)
            .map(|item| item.path.clone())
            .collect()
    }
}

pub fn open_epub_package(path: &Path) -> Result<(ZipArchive<File>, EpubPackage), DomainError> {
    let mut archive = open_verified_file(path, ArchiveLimits::EPUB)?;
    let package = read_package(&mut archive)?;
    Ok((archive, package))
}

pub(crate) fn read_package<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<EpubPackage, DomainError> {
    let declared_root_file = read_package_document(archive, CONTAINER_PATH, root_file_path)??;
    let ArchiveHref::Entry(root_file) =
        resolve_archive_href("", &declared_root_file, CONTAINER_PATH)?
    else {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB file '{CONTAINER_PATH}' names a package document outside the archive"
        )));
    };
    let root_base = root_file
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    read_package_document(archive, &root_file, |document| {
        parse_opf(document, root_base, &root_file)
    })?
}

enum ArchiveHref {
    Entry(String),
    Remote,
}

fn has_url_scheme(href: &str) -> bool {
    let Some((scheme, _)) = href.split_once(':') else {
        return false;
    };
    scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        })
}

fn resolve_archive_href(
    base_directory: &str,
    href: &str,
    referrer: &str,
) -> Result<ArchiveHref, DomainError> {
    if has_url_scheme(href) {
        return Ok(ArchiveHref::Remote);
    }
    let refused = |reason: &str| {
        DomainError::ExtractionError(format!(
            "The EPUB package file '{referrer}' refers to '{href}', which {reason}"
        ))
    };
    let decoded =
        percent_decoded(href).ok_or_else(|| refused("is not UTF-8 once percent-decoded"))?;
    match normalised_archive_path(base_directory, &decoded) {
        Ok(entry) => Ok(ArchiveHref::Entry(entry)),
        Err(ArchivePathRefusal::ForbiddenCharacter) => {
            Err(refused("holds a NUL character or a backslash"))
        }
        Err(ArchivePathRefusal::OutsideArchive) => Err(refused("points outside the archive")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchivePathRefusal {
    ForbiddenCharacter,
    OutsideArchive,
}

pub(crate) fn normalised_archive_path(
    base_directory: &str,
    decoded: &str,
) -> Result<String, ArchivePathRefusal> {
    if decoded.contains(['\0', '\\']) {
        return Err(ArchivePathRefusal::ForbiddenCharacter);
    }
    let mut segments: Vec<&str> = if decoded.starts_with('/') {
        Vec::new()
    } else {
        base_directory
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect()
    };
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop().ok_or(ArchivePathRefusal::OutsideArchive)?;
            }
            name => segments.push(name),
        }
    }
    Ok(segments.join("/"))
}

fn is_document_media_type(media_type: &str) -> bool {
    let essence = media_type
        .split_once(';')
        .map_or(media_type, |(essence, _)| essence)
        .trim();
    essence.eq_ignore_ascii_case("application/xhtml+xml")
        || essence.eq_ignore_ascii_case("text/html")
}

pub(crate) fn package_entry_name<R: Read + Seek>(
    archive: &ZipArchive<R>,
    name: &str,
) -> Option<String> {
    if archive.index_for_name(name).is_some() {
        return Some(name.to_string());
    }
    let decoded = percent_decoded(name)?;
    archive.index_for_name(&decoded).map(|_| decoded)
}

fn percent_decoded(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| bytes.get(index + 1..index + 3))
            .flatten()
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

fn read_package_document<R: Read + Seek, T>(
    archive: &mut ZipArchive<R>,
    name: &str,
    parse: impl FnOnce(PackageReader<'_>) -> T,
) -> Result<T, DomainError> {
    let entry_name = package_entry_name(archive, name).ok_or_else(|| {
        DomainError::ExtractionError(format!("The EPUB package file '{name}' is missing"))
    })?;
    let mut entry = archive.by_name(&entry_name).map_err(|e| {
        DomainError::ExtractionError(format!("Cannot read EPUB package file '{entry_name}': {e}"))
    })?;
    ensure_package_document_fits(&entry_name, entry.size())?;
    let mut bytes = Vec::new();
    (&mut entry)
        .take(MAX_PACKAGE_DOCUMENT_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            DomainError::ExtractionError(format!(
                "Cannot read EPUB package file '{entry_name}': {e}"
            ))
        })?;
    let text = package_text(bytes, &entry_name)?;
    Ok(parse(PackageReader::new(&text, &entry_name)))
}

const MAX_XML_DECLARATION_BYTES: usize = 256;

#[derive(Clone, Copy)]
enum DeclaredEncoding {
    Utf8,
    Windows1252,
}

impl DeclaredEncoding {
    fn from_label(label: &str) -> Option<Self> {
        let matches = |names: &[&str]| names.iter().any(|name| name.eq_ignore_ascii_case(label));
        if matches(&["utf-8", "utf8", "us-ascii", "ascii"]) {
            Some(Self::Utf8)
        } else if matches(&["iso-8859-1", "latin1", "windows-1252"]) {
            Some(Self::Windows1252)
        } else {
            None
        }
    }
}

fn declared_encoding_label(bytes: &[u8]) -> Option<&str> {
    let declaration = bytes.strip_prefix(b"<?xml")?;
    let window = &declaration[..declaration.len().min(MAX_XML_DECLARATION_BYTES)];
    let end = window.windows(2).position(|pair| pair == b"?>")?;
    let declaration = std::str::from_utf8(&window[..end]).ok()?;
    let (_, after_name) = declaration.split_once("encoding")?;
    let value = after_name.trim_start().strip_prefix('=')?.trim_start();
    let quote = value
        .chars()
        .next()
        .filter(|quote| matches!(quote, '"' | '\''))?;
    value[1..].split(quote).next()
}

const WINDOWS_1252_0X80_TO_0X9F: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

fn windows_1252_char(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252_0X80_TO_0X9F[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn windows_1252_text(bytes: &[u8]) -> String {
    let decoded_bytes = bytes
        .iter()
        .map(|&byte| windows_1252_char(byte).len_utf8())
        .sum();
    let mut text = String::with_capacity(decoded_bytes);
    text.extend(bytes.iter().map(|&byte| windows_1252_char(byte)));
    text
}

fn package_text(bytes: Vec<u8>, entry_name: &str) -> Result<String, DomainError> {
    let undecodable = || {
        DomainError::ExtractionError(format!(
            "The EPUB package file '{entry_name}' is neither UTF-8 nor UTF-16 with a byte order mark"
        ))
    };
    let declared = match bytes.as_slice() {
        [0xEF, 0xBB, 0xBF, rest @ ..] => {
            return String::from_utf8(rest.to_vec()).map_err(|_| undecodable())
        }
        [0xFF, 0xFE, rest @ ..] => {
            return utf16_text(rest, u16::from_le_bytes).ok_or_else(undecodable)
        }
        [0xFE, 0xFF, rest @ ..] => {
            return utf16_text(rest, u16::from_be_bytes).ok_or_else(undecodable)
        }
        _ => declared_encoding_label(&bytes)
            .map(|label| (label.to_string(), DeclaredEncoding::from_label(label))),
    };
    match declared {
        None | Some((_, Some(DeclaredEncoding::Utf8))) => String::from_utf8(bytes).map_err(|_| undecodable()),
        Some((_, Some(DeclaredEncoding::Windows1252))) => Ok(windows_1252_text(&bytes)),
        Some((label, None)) => Err(DomainError::ExtractionError(format!(
            "The EPUB package file '{entry_name}' declares the encoding '{label}', which is not supported: package files must be UTF-8, UTF-16 with a byte order mark, ISO-8859-1 or Windows-1252"
        ))),
    }
}

fn utf16_text(bytes: &[u8], code_unit: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    char::decode_utf16(pairs.iter().map(|pair| code_unit(*pair)))
        .collect::<Result<String, _>>()
        .ok()
}

const HTML_CHARACTER_ENTITIES: [(&str, &str); 24] = [
    ("nbsp", "\u{a0}"),
    ("copy", "\u{a9}"),
    ("reg", "\u{ae}"),
    ("trade", "\u{2122}"),
    ("mdash", "\u{2014}"),
    ("ndash", "\u{2013}"),
    ("hellip", "\u{2026}"),
    ("laquo", "\u{ab}"),
    ("raquo", "\u{bb}"),
    ("lsquo", "\u{2018}"),
    ("rsquo", "\u{2019}"),
    ("ldquo", "\u{201c}"),
    ("rdquo", "\u{201d}"),
    ("bull", "\u{2022}"),
    ("middot", "\u{b7}"),
    ("deg", "\u{b0}"),
    ("eacute", "\u{e9}"),
    ("egrave", "\u{e8}"),
    ("agrave", "\u{e0}"),
    ("ccedil", "\u{e7}"),
    ("uuml", "\u{fc}"),
    ("ouml", "\u{f6}"),
    ("auml", "\u{e4}"),
    ("szlig", "\u{df}"),
];

fn named_entity(name: &str) -> Option<&'static str> {
    resolve_xml_entity(name).or_else(|| {
        HTML_CHARACTER_ENTITIES
            .iter()
            .find(|(entity, _)| *entity == name)
            .map(|(_, character)| *character)
    })
}

fn declares_internal_subset(doctype: &str) -> bool {
    let mut open_quote = None;
    for character in doctype.chars() {
        match (open_quote, character) {
            (Some(quote), _) if character == quote => open_quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => open_quote = Some(character),
            (None, '[') => return true,
            (None, _) => {}
        }
    }
    false
}

struct PackageAttribute {
    local_name: String,
    value: String,
}

enum PackageEvent<'a> {
    Start {
        depth: usize,
        local_name: String,
        namespace: Option<String>,
        attributes: Vec<PackageAttribute>,
    },
    Text(Cow<'a, str>),
    End {
        depth: usize,
        local_name: String,
    },
}

struct PackageReader<'a> {
    reader: NsReader<&'a [u8]>,
    document_name: &'a str,
    open_elements: usize,
    root_closed: bool,
    doctype_seen: bool,
}

impl<'a> PackageReader<'a> {
    fn new(text: &'a str, document_name: &'a str) -> Self {
        let mut reader = NsReader::from_str(text);
        let config = reader.config_mut();
        config.expand_empty_elements = true;
        config.check_comments = true;
        reader
            .resolver_mut()
            .set_max_namespace_bindings(MAX_NAMESPACES_IN_SCOPE - RESERVED_XML_NAMESPACE_BINDINGS);
        Self {
            reader,
            document_name,
            open_elements: 0,
            root_closed: false,
            doctype_seen: false,
        }
    }

    fn refusal(&self, detail: impl std::fmt::Display, position: u64) -> DomainError {
        DomainError::ExtractionError(format!(
            "The EPUB package file '{}' is not well-formed XML or exceeds the package parser limits: {detail} at byte {position}",
            self.document_name
        ))
    }

    fn parser_refusal(&self, error: quick_xml::Error) -> DomainError {
        match error {
            quick_xml::Error::Namespace(NamespaceError::TooManyBindings(_)) => DomainError::ExtractionError(format!(
                "The EPUB package file '{}' has more than {MAX_NAMESPACES_IN_SCOPE} XML namespaces in scope",
                self.document_name
            )),
            other => self.refusal(other, self.reader.error_position()),
        }
    }

    fn limit_refusal(&self, detail: impl std::fmt::Display) -> DomainError {
        self.refusal(detail, self.reader.buffer_position())
    }

    fn next_event(&mut self) -> Result<Option<PackageEvent<'a>>, DomainError> {
        loop {
            let (namespace, event) = match self.reader.read_resolved_event() {
                Ok((ResolveResult::Bound(namespace), event)) => {
                    (Some(namespace.as_ref().to_string()), event)
                }
                Ok((ResolveResult::Unbound, event)) => (None, event),
                Ok((ResolveResult::Unknown(prefix), _)) => {
                    return Err(self.limit_refusal(format_args!(
                        "the namespace prefix '{prefix}' is not declared"
                    )));
                }
                Err(error) => return Err(self.parser_refusal(error)),
            };
            match event {
                Event::Start(start) => return self.start(namespace, &start).map(Some),
                Event::End(end) => {
                    let depth = self.open_elements;
                    self.open_elements = depth.saturating_sub(1);
                    self.root_closed = self.open_elements == 0;
                    return Ok(Some(PackageEvent::End {
                        depth,
                        local_name: end.local_name().as_ref().to_string(),
                    }));
                }
                Event::Text(text) => {
                    let content = text.xml_content(XmlVersion::Implicit1_0);
                    if self.open_elements > 0 {
                        return Ok(Some(PackageEvent::Text(content)));
                    }
                    if !content.trim().is_empty() {
                        return Err(self.limit_refusal("text appears outside the root element"));
                    }
                }
                Event::CData(data) => {
                    self.ensure_inside_root("character data")?;
                    return Ok(Some(PackageEvent::Text(
                        data.xml_content(XmlVersion::Implicit1_0),
                    )));
                }
                Event::GeneralRef(reference) => {
                    self.ensure_inside_root("an entity reference")?;
                    return self
                        .referenced_text(&reference)
                        .map(|text| Some(PackageEvent::Text(Cow::Owned(text))));
                }
                Event::DocType(doctype) => self.check_doctype(&doctype.into_inner())?,
                Event::Eof if self.open_elements > 0 => {
                    return Err(self.limit_refusal("the document ends inside an open element"));
                }
                Event::Eof if !self.root_closed => {
                    return Err(self.limit_refusal("the document has no root element"))
                }
                Event::Eof => return Ok(None),
                Event::Empty(_) | Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
            }
        }
    }

    fn ensure_inside_root(&self, what: &str) -> Result<(), DomainError> {
        if self.open_elements == 0 {
            return Err(self.limit_refusal(format_args!("{what} appears outside the root element")));
        }
        Ok(())
    }

    fn check_doctype(&mut self, doctype: &str) -> Result<(), DomainError> {
        if self.doctype_seen || self.open_elements > 0 || self.root_closed {
            return Err(self.limit_refusal("a DOCTYPE appears after the start of the document"));
        }
        self.doctype_seen = true;
        if declares_internal_subset(doctype) {
            return Err(DomainError::ExtractionError(format!(
                "The EPUB package file '{}' declares a DOCTYPE with an internal subset, which EPUB package files must not contain",
                self.document_name
            )));
        }
        Ok(())
    }

    fn referenced_text(&self, reference: &BytesRef<'_>) -> Result<String, DomainError> {
        let text = match reference.resolve_char_ref() {
            Ok(Some(character)) => Some(character.to_string()),
            Ok(None) => named_entity(reference).map(str::to_string),
            Err(error) => return Err(self.limit_refusal(error)),
        };
        text.ok_or_else(|| {
            self.limit_refusal(format_args!(
                "the entity '&{};' is neither a character reference, a predefined XML entity nor a supported HTML character entity",
                &**reference
            ))
        })
    }

    fn start(
        &mut self,
        namespace: Option<String>,
        start: &BytesStart<'_>,
    ) -> Result<PackageEvent<'a>, DomainError> {
        if self.root_closed {
            return Err(self.limit_refusal("the document has more than one root element"));
        }
        self.open_elements += 1;
        if self.open_elements > MAX_PACKAGE_ELEMENT_DEPTH {
            return Err(DomainError::ExtractionError(format!(
                "The EPUB package file '{}' nests elements deeper than {MAX_PACKAGE_ELEMENT_DEPTH} levels",
                self.document_name
            )));
        }
        if start.name().as_ref().len() > MAX_XML_NAME_BYTES {
            return Err(self.limit_refusal(format_args!(
                "an element name is longer than {MAX_XML_NAME_BYTES} bytes"
            )));
        }
        let mut attributes = Vec::new();
        for (index, attribute) in start.attributes().enumerate() {
            if index == MAX_ATTRIBUTES_PER_ELEMENT {
                return Err(self.limit_refusal(format_args!(
                    "an element has more than {MAX_ATTRIBUTES_PER_ELEMENT} attributes"
                )));
            }
            let attribute = attribute.map_err(|error| self.limit_refusal(error))?;
            if attribute.key.as_ref().len() > MAX_XML_NAME_BYTES {
                return Err(self.limit_refusal(format_args!(
                    "an attribute name is longer than {MAX_XML_NAME_BYTES} bytes"
                )));
            }
            if attribute.value.len() > MAX_ESCAPED_ATTRIBUTE_VALUE_BYTES {
                return Err(self.limit_refusal(format_args!(
                    "an attribute value is longer than {MAX_ESCAPED_ATTRIBUTE_VALUE_BYTES} bytes before unescaping"
                )));
            }
            let value = attribute
                .normalized_value_with(XmlVersion::Implicit1_0, 1, named_entity)
                .map_err(|error| self.limit_refusal(error))?;
            if value.len() > MAX_ATTRIBUTE_VALUE_BYTES {
                return Err(self.limit_refusal(format_args!(
                    "an attribute value is longer than {MAX_ATTRIBUTE_VALUE_BYTES} bytes"
                )));
            }
            if attribute.key.as_namespace_binding().is_none() {
                attributes.push(PackageAttribute {
                    local_name: attribute.key.local_name().as_ref().to_string(),
                    value: value.into_owned(),
                });
            }
        }
        Ok(PackageEvent::Start {
            depth: self.open_elements,
            local_name: start.local_name().as_ref().to_string(),
            namespace,
            attributes,
        })
    }
}

fn root_file_path(mut container: PackageReader<'_>) -> Result<String, DomainError> {
    while let Some(event) = container.next_event()? {
        if let PackageEvent::Start {
            local_name,
            attributes,
            ..
        } = event
        {
            let full_path = (local_name == "rootfile")
                .then(|| attribute(&attributes, "full-path"))
                .flatten();
            if let Some(full_path) = full_path {
                return Ok(full_path);
            }
        }
    }
    Err(DomainError::ExtractionError(format!(
        "The EPUB file '{CONTAINER_PATH}' names no package document"
    )))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpfSection {
    Other,
    Metadata,
    Manifest,
    Spine,
}

#[derive(Clone, PartialEq, Eq)]
enum MetadataField {
    Title {
        id: Option<String>,
    },
    Description,
    Language,
    Publisher,
    Date {
        event: Option<String>,
    },
    Identifier {
        scheme: Option<String>,
    },
    Creator {
        id: Option<String>,
        role: Option<String>,
        file_as: Option<String>,
        is_contributor: bool,
    },
    Refinement {
        target: String,
        property: String,
    },
    Subject,
    Collection {
        id: Option<String>,
    },
}

const REFINED_PROPERTIES: [&str; 4] = ["role", "file-as", "collection-type", "group-position"];
const MAX_PACKAGE_SUBJECTS: usize = MAX_TAGS_PER_BOOK;
const MAX_PACKAGE_COLLECTIONS: usize = 8;
const MAX_PACKAGE_DATES: usize = 8;
const MAX_PACKAGE_DATE_CHARS: usize = 64;
const MAX_PACKAGE_LANGUAGE_CHARS: usize = 64;
const MAX_PACKAGE_CREATORS: usize = MAX_CONTRIBUTORS_PER_BOOK;
const MAX_PACKAGE_REFINEMENTS: usize = MAX_CONTRIBUTORS_PER_BOOK * REFINED_PROPERTIES.len();

impl MetadataField {
    fn from_dublin_core(
        local_name: &str,
        attributes: &[PackageAttribute],
        metadata: &PackageMetadata,
    ) -> Option<Self> {
        match local_name {
            "title" if metadata.title.is_none() => Some(Self::Title {
                id: attribute(attributes, "id"),
            }),
            "language" if metadata.languages.len() < MAX_LANGUAGES_PER_BOOK => Some(Self::Language),
            "publisher" if metadata.publisher.is_none() => Some(Self::Publisher),
            "date" if metadata.dates.len() < MAX_PACKAGE_DATES => Some(Self::Date {
                event: attribute(attributes, "event"),
            }),
            "identifier" if metadata.identifiers.len() < MAX_IDENTIFIERS_PER_BOOK => {
                Some(Self::Identifier {
                    scheme: attribute(attributes, "scheme"),
                })
            }
            "description" if metadata.description.is_none() => Some(Self::Description),
            "subject" if metadata.subjects.len() < MAX_PACKAGE_SUBJECTS => Some(Self::Subject),
            "creator" | "contributor" if metadata.creators.len() < MAX_PACKAGE_CREATORS => {
                Some(Self::Creator {
                    id: attribute(attributes, "id"),
                    role: attribute(attributes, "role"),
                    file_as: attribute(attributes, "file-as"),
                    is_contributor: local_name == "contributor",
                })
            }
            _ => None,
        }
    }

    fn from_meta(attributes: &[PackageAttribute], metadata: &PackageMetadata) -> Option<Self> {
        if attribute(attributes, "property").as_deref() == Some("belongs-to-collection") {
            return (metadata.collections.len() < MAX_PACKAGE_COLLECTIONS).then(|| {
                Self::Collection {
                    id: attribute(attributes, "id"),
                }
            });
        }
        if metadata.refinements.len() >= MAX_PACKAGE_REFINEMENTS {
            return None;
        }
        let target = attribute(attributes, "refines")?;
        let property = attribute(attributes, "property")
            .filter(|property| REFINED_PROPERTIES.contains(&property.as_str()))?;
        Some(Self::Refinement { target, property })
    }

    fn store(self, text: String, metadata: &mut PackageMetadata) {
        match self {
            Self::Title { id } => {
                metadata.title = Some(text);
                metadata.title_id = id;
            }
            Self::Language => metadata.languages.push(text),
            Self::Publisher => metadata.publisher = Some(text),
            Self::Date { event } => metadata.dates.push((event, text)),
            Self::Identifier { scheme } => metadata.identifiers.push((scheme, text)),
            Self::Description => metadata.description = Some(text),
            Self::Creator {
                id,
                role,
                file_as,
                is_contributor,
            } => metadata.creators.push(PackageCreator {
                id,
                name: text,
                role,
                file_as,
                is_contributor,
            }),
            Self::Refinement { target, property } => metadata.refinements.push(Refinement {
                target: target.trim_start_matches('#').to_string(),
                property,
                value: text,
            }),
            Self::Subject => metadata.subjects.push(text),
            Self::Collection { id } => metadata.collections.push((id, text)),
        }
    }

    fn domain_limit(&self) -> (&'static str, usize) {
        match self {
            Self::Title { .. } => ("Book title", MAX_BOOK_TITLE_CHARS),
            Self::Language => ("Language", MAX_PACKAGE_LANGUAGE_CHARS),
            Self::Publisher => ("Publisher", MAX_PUBLISHER_CHARS),
            Self::Date { .. } => ("Publication date", MAX_PACKAGE_DATE_CHARS),
            Self::Identifier { .. } => ("Identifier", MAX_IDENTIFIER_VALUE_CHARS),
            Self::Creator { .. } | Self::Refinement { .. } => {
                ("Author byline", MAX_AUTHOR_BYLINE_CHARS)
            }
            Self::Subject => ("Tag", MAX_TAG_CHARS),
            Self::Collection { .. } => ("Series", MAX_SERIES_NAME_CHARS),
            Self::Description => ("Book description", MAX_BOOK_DESCRIPTION_CHARS),
        }
    }
}

struct FieldCapture {
    field: MetadataField,
    depth: usize,
    text: String,
    chars: usize,
}

impl FieldCapture {
    fn new(field: MetadataField, depth: usize) -> Self {
        Self {
            field,
            depth,
            text: String::new(),
            chars: 0,
        }
    }

    fn append(&mut self, fragment: &str) -> Result<(), DomainError> {
        let (label, max_chars) = self.field.domain_limit();
        let remaining_chars = max_chars * METADATA_CAPTURE_SLACK - self.chars;
        if fragment.chars().nth(remaining_chars).is_some() {
            return Err(unusable_metadata(longer_than_limit(label, max_chars)));
        }
        self.chars += fragment.chars().count();
        self.text.push_str(fragment);
        Ok(())
    }
}

const STRUCTURAL_ELEMENTS: [&str; 4] = ["package", "metadata", "manifest", "spine"];

#[derive(Default)]
struct StructuralElementsSeen([bool; STRUCTURAL_ELEMENTS.len()]);

impl StructuralElementsSeen {
    fn record(&mut self, local_name: &str, root_file: &str) -> Result<(), DomainError> {
        let Some(index) = STRUCTURAL_ELEMENTS
            .iter()
            .position(|element| *element == local_name)
        else {
            return Ok(());
        };
        if std::mem::replace(&mut self.0[index], true) {
            return Err(DomainError::ExtractionError(format!(
                "The EPUB package document '{root_file}' holds more than one <{local_name}> element"
            )));
        }
        Ok(())
    }

    fn has(&self, local_name: &str) -> bool {
        STRUCTURAL_ELEMENTS
            .iter()
            .position(|element| *element == local_name)
            .is_some_and(|index| self.0[index])
    }
}

fn attribute(attributes: &[PackageAttribute], local_name: &str) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.local_name == local_name)
        .map(|attribute| attribute.value.clone())
}

fn is_cover_image(properties: Option<&str>) -> bool {
    properties.is_some_and(|properties| {
        properties
            .split_ascii_whitespace()
            .any(|property| property == "cover-image")
    })
}

fn insert_manifest_item(
    package: &mut EpubPackage,
    attributes: &[PackageAttribute],
    root_base: &str,
    root_file: &str,
) -> Result<(), DomainError> {
    let id = attribute(attributes, "id");
    let href = attribute(attributes, "href");
    let media_type = attribute(attributes, "media-type");
    let (Some(id), Some(href), Some(media_type)) = (id, href, media_type) else {
        return Ok(());
    };
    if package.manifest.contains_key(&id) {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB package document '{root_file}' declares the manifest id '{id}' more than once"
        )));
    }
    let ArchiveHref::Entry(path) = resolve_archive_href(root_base, &href, root_file)? else {
        return Ok(());
    };
    if package.cover_image_id.is_none()
        && is_cover_image(attribute(attributes, "properties").as_deref())
    {
        package.cover_image_id = Some(id.clone());
    }
    package
        .manifest
        .insert(id, ManifestItem { path, media_type });
    Ok(())
}

fn parse_opf(
    mut opf: PackageReader<'_>,
    root_base: &str,
    root_file: &str,
) -> Result<EpubPackage, DomainError> {
    let mut package = EpubPackage {
        metadata: PackageMetadata::default(),
        manifest: HashMap::new(),
        cover_image_id: None,
        spine: Vec::new(),
    };
    let mut section = OpfSection::Other;
    let mut seen = StructuralElementsSeen::default();
    let mut capture: Option<FieldCapture> = None;
    while let Some(event) = opf.next_event()? {
        match event {
            PackageEvent::Start {
                depth,
                local_name,
                namespace,
                attributes,
            } => {
                seen.record(&local_name, root_file)?;
                match (section, local_name.as_str()) {
                    (_, "metadata") => section = OpfSection::Metadata,
                    (_, "manifest") => section = OpfSection::Manifest,
                    (_, "spine") => section = OpfSection::Spine,
                    (OpfSection::Manifest, "item") => {
                        insert_manifest_item(&mut package, &attributes, root_base, root_file)?;
                    }
                    (OpfSection::Spine, "itemref") => {
                        if let Some(idref) = attribute(&attributes, "idref") {
                            package.spine.push(idref);
                        }
                    }
                    (OpfSection::Metadata, "meta")
                        if package.metadata.cover_id.is_none()
                            && attribute(&attributes, "name").as_deref() == Some("cover") =>
                    {
                        package.metadata.cover_id = attribute(&attributes, "content");
                    }
                    (OpfSection::Metadata, "meta") if capture.is_none() => {
                        package.metadata.record_calibre_meta(&attributes);
                        capture = MetadataField::from_meta(&attributes, &package.metadata)
                            .map(|field| FieldCapture::new(field, depth));
                    }
                    (OpfSection::Metadata, local_name)
                        if capture.is_none()
                            && namespace.as_deref() == Some(DUBLIN_CORE_NAMESPACE) =>
                    {
                        capture = MetadataField::from_dublin_core(
                            local_name,
                            &attributes,
                            &package.metadata,
                        )
                        .map(|field| FieldCapture::new(field, depth));
                    }
                    _ => {}
                }
            }
            PackageEvent::Text(text) => {
                if let Some(capture) = capture.as_mut() {
                    capture.append(&text)?;
                }
            }
            PackageEvent::End { depth, local_name } => {
                if let Some(finished) = capture.take_if(|capture| capture.depth == depth) {
                    finished.field.store(finished.text, &mut package.metadata);
                }
                if matches!(local_name.as_str(), "metadata" | "manifest" | "spine") {
                    section = OpfSection::Other;
                }
            }
        }
    }
    if !seen.has("manifest") || !seen.has("spine") {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB package document '{root_file}' has no manifest or no spine"
        )));
    }
    Ok(package)
}

fn non_blank(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}
