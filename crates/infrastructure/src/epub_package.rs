use crate::archive::{open_verified_file, ArchiveLimits};
use domain::{ensure_package_document_fits, DomainError, MAX_PACKAGE_DOCUMENT_BYTES};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;
use xml::reader::{ParserConfig, XmlEvent};
use zip::ZipArchive;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const DUBLIN_CORE_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";
const MAX_PACKAGE_ELEMENT_DEPTH: usize = 64;
const MAX_NAMESPACES_IN_SCOPE: usize = 32;
const MAX_ATTRIBUTES_PER_ELEMENT: usize = 256;
const MAX_ATTRIBUTE_VALUE_BYTES: usize = 64 * 1024;
const MAX_XML_NAME_BYTES: usize = 1024;
const MAX_ENTITY_EXPANSION_CHARS: usize = 1024;
const MAX_ENTITY_EXPANSION_DEPTH: u8 = 1;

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
    creator: Option<String>,
    description: Option<String>,
    cover_id: Option<String>,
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

    pub fn creator(&self) -> Option<&str> {
        self.metadata.creator.as_deref()
    }

    pub fn description(&self) -> Option<&str> {
        self.metadata.description.as_deref()
    }

    pub fn cover(&self) -> Option<EpubCover<'_>> {
        let cover_id = self.cover_image_id.as_ref().or(self.metadata.cover_id.as_ref())?;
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

    pub fn document_paths(&self) -> BTreeSet<String> {
        let manifest_documents = self
            .manifest
            .values()
            .filter(|item| item.is_document());
        let spine_documents = self.spine.iter().filter_map(|idref| self.manifest.get(idref));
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

fn read_package<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Result<EpubPackage, DomainError> {
    let root_file = read_package_document(archive, CONTAINER_PATH, |container| root_file_path(container))??;
    let root_base = Path::new(&root_file).parent().unwrap_or(Path::new(""));
    let parsed = read_package_document(archive, &root_file, |document| parse_opf(document, root_base, &root_file))??;
    if let Some(toc_path) = parsed.toc_id.as_ref().and_then(|id| parsed.package.manifest.get(id)) {
        if let Some(entry_name) = package_entry_name(archive, &toc_path.path) {
            let declared = declared_size(archive, &entry_name)?;
            ensure_package_document_fits(&entry_name, declared)?;
        }
    }
    Ok(parsed.package)
}

fn is_document_media_type(media_type: &str) -> bool {
    let essence = media_type.split_once(';').map_or(media_type, |(essence, _)| essence).trim();
    essence.eq_ignore_ascii_case("application/xhtml+xml") || essence.eq_ignore_ascii_case("text/html")
}

pub(crate) fn package_entry_name<R: Read + Seek>(archive: &ZipArchive<R>, name: &str) -> Option<String> {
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

fn declared_size<R: Read + Seek>(archive: &mut ZipArchive<R>, entry_name: &str) -> Result<u64, DomainError> {
    archive
        .by_name(entry_name)
        .map(|entry| entry.size())
        .map_err(|e| DomainError::ExtractionError(format!("Cannot read EPUB package file '{entry_name}': {e}")))
}

fn read_package_document<R: Read + Seek, T>(
    archive: &mut ZipArchive<R>,
    name: &str,
    parse: impl FnOnce(BufReader<&mut dyn Read>) -> T,
) -> Result<T, DomainError> {
    let entry_name = package_entry_name(archive, name)
        .ok_or_else(|| DomainError::ExtractionError(format!("The EPUB package file '{name}' is missing")))?;
    let mut entry = archive
        .by_name(&entry_name)
        .map_err(|e| DomainError::ExtractionError(format!("Cannot read EPUB package file '{entry_name}': {e}")))?;
    ensure_package_document_fits(&entry_name, entry.size())?;
    let mut bounded = (&mut entry).take(MAX_PACKAGE_DOCUMENT_BYTES);
    Ok(parse(BufReader::new(&mut bounded)))
}

struct PackageEvent {
    depth: usize,
    event: XmlEvent,
}

fn package_parser_config() -> ParserConfig {
    ParserConfig::new()
        .add_entity("nbsp", "\u{a0}")
        .add_entity("copy", "\u{a9}")
        .add_entity("reg", "\u{ae}")
        .max_entity_expansion_length(MAX_ENTITY_EXPANSION_CHARS)
        .max_entity_expansion_depth(MAX_ENTITY_EXPANSION_DEPTH)
        .max_name_length(MAX_XML_NAME_BYTES)
        .max_attributes(MAX_ATTRIBUTES_PER_ELEMENT)
        .max_attribute_length(MAX_ATTRIBUTE_VALUE_BYTES)
        .max_data_length(MAX_PACKAGE_DOCUMENT_BYTES as usize)
}

fn package_events<R: Read>(document: R, document_name: &str) -> impl Iterator<Item = Result<PackageEvent, DomainError>> {
    let document_name = document_name.to_string();
    let mut open_elements = 0usize;
    package_parser_config()
        .create_reader(document)
        .into_iter()
        .map(move |parsed| {
            let event = parsed.map_err(|error| {
                DomainError::ExtractionError(format!(
                    "The EPUB package file '{document_name}' is not well-formed XML or exceeds the package parser limits: {error}"
                ))
            })?;
            let depth = match &event {
                XmlEvent::Doctype { .. } => {
                    return Err(DomainError::ExtractionError(format!(
                        "The EPUB package file '{document_name}' declares a DOCTYPE, which EPUB package files must not contain"
                    )));
                }
                XmlEvent::StartElement { namespace, .. } if namespace.0.len() > MAX_NAMESPACES_IN_SCOPE => {
                    return Err(DomainError::ExtractionError(format!(
                        "The EPUB package file '{document_name}' has more than {MAX_NAMESPACES_IN_SCOPE} XML namespaces in scope"
                    )));
                }
                XmlEvent::StartElement { .. } => {
                    open_elements += 1;
                    open_elements
                }
                XmlEvent::EndElement { .. } => {
                    let closed_depth = open_elements;
                    open_elements = open_elements.saturating_sub(1);
                    closed_depth
                }
                _ => open_elements,
            };
            if depth > MAX_PACKAGE_ELEMENT_DEPTH {
                return Err(DomainError::ExtractionError(format!(
                    "The EPUB package file '{document_name}' nests elements deeper than {MAX_PACKAGE_ELEMENT_DEPTH} levels"
                )));
            }
            Ok(PackageEvent { depth, event })
        })
}

fn root_file_path<R: Read>(container: R) -> Result<String, DomainError> {
    for package_event in package_events(container, CONTAINER_PATH) {
        if let XmlEvent::StartElement { name, attributes, .. } = package_event?.event {
            let full_path = (name.local_name == "rootfile").then(|| attribute(&attributes, "full-path")).flatten();
            if let Some(full_path) = full_path {
                return Ok(full_path);
            }
        }
    }
    Err(DomainError::ExtractionError(format!(
        "The EPUB file '{CONTAINER_PATH}' names no package document"
    )))
}

struct ParsedOpf {
    package: EpubPackage,
    toc_id: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpfSection {
    Other,
    Metadata,
    Manifest,
    Spine,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MetadataField {
    Title,
    Creator,
    Description,
}

impl MetadataField {
    fn from_dublin_core(local_name: &str) -> Option<Self> {
        match local_name {
            "title" => Some(Self::Title),
            "creator" => Some(Self::Creator),
            "description" => Some(Self::Description),
            _ => None,
        }
    }

    fn slot(self, metadata: &mut PackageMetadata) -> &mut Option<String> {
        match self {
            Self::Title => &mut metadata.title,
            Self::Creator => &mut metadata.creator,
            Self::Description => &mut metadata.description,
        }
    }
}

struct FieldCapture {
    field: MetadataField,
    depth: usize,
    text: String,
}

const STRUCTURAL_ELEMENTS: [&str; 4] = ["package", "metadata", "manifest", "spine"];

#[derive(Default)]
struct StructuralElementsSeen([bool; STRUCTURAL_ELEMENTS.len()]);

impl StructuralElementsSeen {
    fn record(&mut self, local_name: &str, root_file: &str) -> Result<(), DomainError> {
        let Some(index) = STRUCTURAL_ELEMENTS.iter().position(|element| *element == local_name) else {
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

fn attribute(attributes: &[xml::attribute::OwnedAttribute], local_name: &str) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.name.local_name == local_name)
        .map(|attribute| attribute.value.clone())
}

fn archive_path(root_base: &Path, href: &str) -> String {
    root_base.join(href).to_string_lossy().replace('\\', "/")
}

fn is_cover_image(properties: Option<&str>) -> bool {
    properties.is_some_and(|properties| properties.split_ascii_whitespace().any(|property| property == "cover-image"))
}

fn insert_manifest_item(
    package: &mut EpubPackage,
    attributes: &[xml::attribute::OwnedAttribute],
    root_base: &Path,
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
    if package.cover_image_id.is_none() && is_cover_image(attribute(attributes, "properties").as_deref()) {
        package.cover_image_id = Some(id.clone());
    }
    let path = archive_path(root_base, &href);
    package.manifest.insert(id, ManifestItem { path, media_type });
    Ok(())
}

fn parse_opf<R: Read>(opf: R, root_base: &Path, root_file: &str) -> Result<ParsedOpf, DomainError> {
    let mut package = EpubPackage {
        metadata: PackageMetadata::default(),
        manifest: HashMap::new(),
        cover_image_id: None,
        spine: Vec::new(),
    };
    let mut toc_id = None;
    let mut section = OpfSection::Other;
    let mut seen = StructuralElementsSeen::default();
    let mut capture: Option<FieldCapture> = None;
    for package_event in package_events(opf, root_file) {
        let PackageEvent { depth, event } = package_event?;
        match event {
            XmlEvent::StartElement { name, attributes, .. } => {
                seen.record(&name.local_name, root_file)?;
                match (section, name.local_name.as_str()) {
                    (_, "metadata") => section = OpfSection::Metadata,
                    (_, "manifest") => section = OpfSection::Manifest,
                    (_, "spine") => {
                        section = OpfSection::Spine;
                        toc_id = attribute(&attributes, "toc");
                    }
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
                    (OpfSection::Metadata, local_name)
                        if capture.is_none() && name.namespace.as_deref() == Some(DUBLIN_CORE_NAMESPACE) =>
                    {
                        capture = MetadataField::from_dublin_core(local_name)
                            .filter(|field| field.slot(&mut package.metadata).is_none())
                            .map(|field| FieldCapture {
                                field,
                                depth,
                                text: String::new(),
                            });
                    }
                    _ => {}
                }
            }
            XmlEvent::Characters(text) | XmlEvent::CData(text) => {
                if let Some(capture) = capture.as_mut() {
                    capture.text.push_str(&text);
                }
            }
            XmlEvent::EndElement { name } => {
                if let Some(finished) = capture.take_if(|capture| capture.depth == depth) {
                    *finished.field.slot(&mut package.metadata) = Some(finished.text);
                }
                if matches!(name.local_name.as_str(), "metadata" | "manifest" | "spine") {
                    section = OpfSection::Other;
                }
            }
            _ => {}
        }
    }
    if !seen.has("manifest") || !seen.has("spine") {
        return Err(DomainError::ExtractionError(format!(
            "The EPUB package document '{root_file}' has no manifest or no spine"
        )));
    }
    Ok(ParsedOpf { package, toc_id })
}
