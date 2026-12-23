use crate::pdf_pages::PdfPageLimits;
use async_trait::async_trait;
use domain::{
    split_byline, BookFormat, DomainError, ExtractedContributor, ExtractedMetadata, FormatExtractor,
};
use hayro::hayro_syntax::Pdf;
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

pub struct PdfExtractor;

impl PdfExtractor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for PdfExtractor {
    fn default() -> Self {
        Self::new()
    }
}

fn is_pdf_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x00 | 0x0C)
}

fn is_pdf_delimiter_or_whitespace(b: u8) -> bool {
    is_pdf_whitespace(b)
        || matches!(
            b,
            b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
        )
}

pub(crate) fn decode_pdf_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16_chars: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        let decoded = String::from_utf16_lossy(&u16_chars);
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    } else if let Ok(valid_utf8) = std::str::from_utf8(bytes) {
        let trimmed = valid_utf8.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    } else {
        let decoded: String = bytes.iter().map(|&b| b as char).collect();
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn parse_pdf_string(slice: &[u8]) -> Option<(String, usize)> {
    let mut offset = 0;
    while offset < slice.len() && is_pdf_whitespace(slice[offset]) {
        offset += 1;
    }
    if offset >= slice.len() {
        return None;
    }

    match slice[offset] {
        b'(' => {
            let mut depth = 1usize;
            let mut escaped = false;
            let mut val_bytes = Vec::new();
            let mut idx = offset + 1;

            while idx < slice.len() {
                let b = slice[idx];
                if escaped {
                    match b {
                        b'n' => val_bytes.push(b'\n'),
                        b'r' => val_bytes.push(b'\r'),
                        b't' => val_bytes.push(b'\t'),
                        b'b' => val_bytes.push(0x08),
                        b'f' => val_bytes.push(0x0C),
                        b'(' => val_bytes.push(b'('),
                        b')' => val_bytes.push(b')'),
                        b'\\' => val_bytes.push(b'\\'),
                        _ => val_bytes.push(b),
                    }
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'(' {
                    depth += 1;
                    val_bytes.push(b'(');
                } else if b == b')' {
                    depth -= 1;
                    if depth == 0 {
                        idx += 1;
                        break;
                    }
                    val_bytes.push(b')');
                } else {
                    val_bytes.push(b);
                }
                idx += 1;
            }

            let decoded = decode_pdf_bytes(&val_bytes)?;
            Some((decoded, idx))
        }
        b'<' => {
            if offset + 1 < slice.len() && slice[offset + 1] == b'<' {
                return None;
            }
            let mut hex_digits = Vec::new();
            let mut idx = offset + 1;
            while idx < slice.len() {
                let b = slice[idx];
                if b == b'>' {
                    idx += 1;
                    break;
                }
                if b.is_ascii_hexdigit() {
                    hex_digits.push(b);
                }
                idx += 1;
            }
            if hex_digits.len() % 2 == 1 {
                hex_digits.push(b'0');
            }
            let mut raw_bytes = Vec::new();
            for chunk in hex_digits.as_chunks::<2>().0 {
                if let Ok(s) = std::str::from_utf8(chunk) {
                    if let Ok(val) = u8::from_str_radix(s, 16) {
                        raw_bytes.push(val);
                    }
                }
            }
            let decoded = decode_pdf_bytes(&raw_bytes)?;
            Some((decoded, idx))
        }
        _ => None,
    }
}

fn xmp_block_value(block: &str, close_tag_len: usize) -> Option<String> {
    if let Some(li_pos) = block.find("<rdf:li") {
        let after_li = &block[li_pos..];
        if let Some(gt_pos) = after_li.find('>') {
            let content_start = gt_pos + 1;
            if let Some(li_end) = after_li[content_start..].find("</rdf:li>") {
                let val = &after_li[content_start..content_start + li_end];
                let decoded = html_escape::decode_html_entities(val.trim()).into_owned();
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        }
    }

    if let Some(gt_pos) = block.find('>') {
        let inner = &block[gt_pos + 1..block.len() - close_tag_len];
        let decoded = html_escape::decode_html_entities(inner.trim()).into_owned();
        if !decoded.is_empty() && !decoded.contains('<') {
            return Some(decoded);
        }
    }

    None
}

pub const PDF_SCAN_STRIDE_BYTES: usize = 4 * 1024 * 1024;
pub const PDF_SCAN_LOOKAHEAD_BYTES: usize = 1024 * 1024;
pub const PDF_SCAN_BUFFER_BYTES: usize = PDF_SCAN_STRIDE_BYTES + PDF_SCAN_LOOKAHEAD_BYTES;
const PDF_HEADER_SEARCH_BYTES: usize = 1024;

struct ScanWindow<'a> {
    bytes: &'a [u8],
    absolute_start: u64,
    match_limit: usize,
}

impl ScanWindow<'_> {
    fn local_offset(&self, absolute: u64) -> usize {
        absolute.saturating_sub(self.absolute_start) as usize
    }

    fn absolute_offset(&self, local: usize) -> u64 {
        self.absolute_start + local as u64
    }

    fn next_match(&self, needle: &[u8], from: usize) -> Option<usize> {
        let found = from + memchr::memmem::find(self.bytes.get(from..)?, needle)?;
        (found < self.match_limit).then_some(found)
    }
}

struct InfoEntryScan {
    key: &'static [u8],
    resume_at: u64,
    last_value: Option<String>,
}

impl InfoEntryScan {
    fn new(key: &'static [u8]) -> Self {
        Self {
            key,
            resume_at: 0,
            last_value: None,
        }
    }

    fn scan(&mut self, window: &ScanWindow<'_>) {
        let mut from = window.local_offset(self.resume_at);
        while let Some(found) = window.next_match(self.key, from) {
            from = found + 1;
            let after_key = found + self.key.len();
            let Some(&next_byte) = window.bytes.get(after_key) else {
                continue;
            };
            if !is_pdf_delimiter_or_whitespace(next_byte) {
                continue;
            }
            if let Some((value, advance)) = parse_pdf_string(&window.bytes[after_key..]) {
                if !value.trim().is_empty() {
                    self.last_value = Some(value);
                }
                from = after_key + advance;
            }
        }
        self.resume_at = window.absolute_offset(from.max(window.match_limit));
    }
}

struct XmpFieldScan {
    open_tag: Vec<u8>,
    close_tag: Vec<u8>,
    resume_at: u64,
    outcome: Option<Option<String>>,
}

impl XmpFieldScan {
    fn new(field_name: &str) -> Self {
        Self {
            open_tag: format!("<dc:{field_name}").into_bytes(),
            close_tag: format!("</dc:{field_name}>").into_bytes(),
            resume_at: 0,
            outcome: None,
        }
    }

    fn scan(&mut self, window: &ScanWindow<'_>) {
        if self.outcome.is_some() {
            return;
        }
        let from = window.local_offset(self.resume_at);
        let Some(found) = window.next_match(&self.open_tag, from) else {
            self.resume_at = window.absolute_offset(from.max(window.match_limit));
            return;
        };
        let tail = &window.bytes[found..];
        let value = memchr::memmem::find(tail, &self.close_tag).and_then(|close| {
            let block = String::from_utf8_lossy(&tail[..close + self.close_tag.len()]);
            xmp_block_value(&block, self.close_tag.len())
        });
        self.outcome = Some(value);
    }

    fn into_value(self) -> Option<String> {
        self.outcome.flatten()
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EmbeddedPdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
}

impl EmbeddedPdfMetadata {
    fn or(self, other: Self) -> Self {
        Self {
            title: self.title.or(other.title),
            author: self.author.or(other.author),
            description: self.description.or(other.description),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScannedPdfMetadata {
    pub info: EmbeddedPdfMetadata,
    pub xmp: EmbeddedPdfMetadata,
}

fn fill_window(reader: &mut impl Read, window: &mut Vec<u8>) -> std::io::Result<bool> {
    let mut filled = window.len();
    window.resize(PDF_SCAN_BUFFER_BYTES, 0);
    while filled < PDF_SCAN_BUFFER_BYTES {
        match reader.read(&mut window[filled..]) {
            Ok(0) => {
                window.truncate(filled);
                return Ok(true);
            }
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => {
                window.truncate(filled);
                return Err(error);
            }
        }
    }
    Ok(false)
}

fn has_pdf_header(first_window: &[u8]) -> bool {
    first_window[..PDF_HEADER_SEARCH_BYTES.min(first_window.len())]
        .windows(5)
        .any(|w| w == b"%PDF-")
}

#[derive(Debug)]
pub enum PdfScanError {
    MissingHeader,
    Read(std::io::Error),
}

pub fn scan_pdf_metadata(mut reader: impl Read) -> Result<ScannedPdfMetadata, PdfScanError> {
    let mut info_entries = [
        InfoEntryScan::new(b"/Title"),
        InfoEntryScan::new(b"/Author"),
        InfoEntryScan::new(b"/Subject"),
    ];
    let mut xmp_fields = [
        XmpFieldScan::new("title"),
        XmpFieldScan::new("creator"),
        XmpFieldScan::new("description"),
    ];
    let mut window = Vec::with_capacity(PDF_SCAN_BUFFER_BYTES);
    let mut absolute_start = 0u64;
    loop {
        let reached_end = fill_window(&mut reader, &mut window).map_err(PdfScanError::Read)?;
        if absolute_start == 0 && !has_pdf_header(&window) {
            return Err(PdfScanError::MissingHeader);
        }
        let match_limit = if reached_end {
            window.len()
        } else {
            PDF_SCAN_STRIDE_BYTES
        };
        let view = ScanWindow {
            bytes: &window,
            absolute_start,
            match_limit,
        };
        info_entries.iter_mut().for_each(|entry| entry.scan(&view));
        xmp_fields.iter_mut().for_each(|field| field.scan(&view));
        if reached_end {
            break;
        }
        window.drain(..PDF_SCAN_STRIDE_BYTES);
        absolute_start += PDF_SCAN_STRIDE_BYTES as u64;
    }
    let [title, author, subject] = info_entries.map(|entry| entry.last_value);
    let [xmp_title, xmp_creator, xmp_description] = xmp_fields.map(XmpFieldScan::into_value);
    Ok(ScannedPdfMetadata {
        info: EmbeddedPdfMetadata {
            title,
            author,
            description: subject,
        },
        xmp: EmbeddedPdfMetadata {
            title: xmp_title,
            author: xmp_creator,
            description: xmp_description,
        },
    })
}

#[async_trait]
impl FormatExtractor for PdfExtractor {
    fn supported_format(&self) -> BookFormat {
        BookFormat::Pdf
    }

    async fn extract_from_path(&self, file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
        let path = file_path.to_path_buf();
        tokio::task::spawn_blocking(move || extract_pdf_metadata(&path))
            .await
            .map_err(|e| {
                DomainError::ExtractionError(format!("Metadata extraction task failed: {e}"))
            })?
    }
}

fn info_text(value: &Option<Box<[u8]>>) -> Option<String> {
    value.as_deref().and_then(decode_pdf_bytes)
}

static ONE_PARSED_PDF: Mutex<()> = Mutex::new(());

fn document_info(file_path: &Path, size_bytes: u64) -> Option<EmbeddedPdfMetadata> {
    if size_bytes > PdfPageLimits::DEFAULT.max_pdf_bytes {
        return None;
    }
    let _parsing = ONE_PARSED_PDF
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let pdf = Pdf::new(std::fs::read(file_path).ok()?).ok()?;
    let info = pdf.metadata();
    Some(EmbeddedPdfMetadata {
        title: info_text(&info.title),
        author: info_text(&info.author),
        description: info_text(&info.subject),
    })
}

fn extract_pdf_metadata(file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
    let read_failed = |e: std::io::Error| {
        DomainError::ExtractionError(format!("Failed to read the PDF file: {e}"))
    };
    let file = std::fs::File::open(file_path).map_err(read_failed)?;
    let size_bytes = file.metadata().map_err(read_failed)?.len();
    let scanned = scan_pdf_metadata(file).map_err(|error| match error {
        PdfScanError::Read(e) => read_failed(e),
        PdfScanError::MissingHeader => DomainError::ExtractionError(
            "The file is not a valid PDF: it has no '%PDF-' header".to_string(),
        ),
    })?;
    let embedded = match document_info(file_path, size_bytes) {
        Some(info) => info.or(scanned.xmp),
        None => scanned.info.or(scanned.xmp),
    };
    let filled = |text: &String| !text.trim().is_empty();
    Ok(ExtractedMetadata {
        title: embedded.title.filter(filled),
        contributors: embedded
            .author
            .map(|author| {
                split_byline(&author.replace(';', "&"))
                    .into_iter()
                    .map(ExtractedContributor::author)
                    .collect()
            })
            .unwrap_or_default(),
        description: embedded.description.filter(filled),
        ..ExtractedMetadata::default()
    })
}
