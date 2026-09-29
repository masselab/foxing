use async_trait::async_trait;
use domain::{BookFormat, DomainError, ExtractedMetadata, FormatExtractor};
use std::path::Path;
use uuid::Uuid;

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

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

fn is_pdf_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x00 | 0x0C)
}

fn is_pdf_delimiter_or_whitespace(b: u8) -> bool {
    is_pdf_whitespace(b) || matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

fn decode_pdf_bytes(bytes: &[u8]) -> Option<String> {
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

fn extract_pdf_info_entry(bytes: &[u8], key: &[u8]) -> Option<String> {
    let mut search_from = 0;
    let mut last_found = None;
    while let Some(pos) = find_subsequence(&bytes[search_from..], key) {
        let actual_pos = search_from + pos;
        let after_key_pos = actual_pos + key.len();
        if after_key_pos < bytes.len() {
            let next_byte = bytes[after_key_pos];
            if is_pdf_delimiter_or_whitespace(next_byte) {
                if let Some((val, advance)) = parse_pdf_string(&bytes[after_key_pos..]) {
                    if !val.trim().is_empty() {
                        last_found = Some(val);
                    }
                    search_from = after_key_pos + advance;
                    continue;
                }
            }
        }
        search_from = actual_pos + 1;
    }
    last_found
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_xmp_field(xml: &str, field_name: &str) -> Option<String> {
    let search_tag = format!("<dc:{field_name}");
    let start_idx = xml.find(&search_tag)?;
    let close_tag = format!("</dc:{field_name}>");
    let end_idx = xml[start_idx..].find(&close_tag)?;
    let block = &xml[start_idx..start_idx + end_idx + close_tag.len()];

    if let Some(li_pos) = block.find("<rdf:li") {
        let after_li = &block[li_pos..];
        if let Some(gt_pos) = after_li.find('>') {
            let content_start = gt_pos + 1;
            if let Some(li_end) = after_li[content_start..].find("</rdf:li>") {
                let val = &after_li[content_start..content_start + li_end];
                let decoded = decode_xml_entities(val.trim());
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        }
    }

    if let Some(gt_pos) = block.find('>') {
        let inner = &block[gt_pos + 1..block.len() - close_tag.len()];
        let decoded = decode_xml_entities(inner.trim());
        if !decoded.is_empty() && !decoded.contains('<') {
            return Some(decoded);
        }
    }

    None
}

fn extract_xmp_metadata(bytes: &[u8]) -> (Option<String>, Option<String>, Option<String>) {
    let text = String::from_utf8_lossy(bytes);
    let title = extract_xmp_field(&text, "title");
    let author = extract_xmp_field(&text, "creator");
    let description = extract_xmp_field(&text, "description");
    (title, author, description)
}

fn parse_filename_metadata(file_path: &Path) -> (Option<String>, Option<String>) {
    let file_stem = match file_path.file_stem().and_then(|s| s.to_str()) {
        Some(s) => s.trim(),
        None => return (None, None),
    };

    let cleaned_stem = if file_stem.len() > 37
        && (file_stem.as_bytes()[36] == b'_' || file_stem.as_bytes()[36] == b'-')
        && Uuid::parse_str(&file_stem[..36]).is_ok()
    {
        &file_stem[37..]
    } else {
        file_stem
    };

    if let Some((author, title)) = cleaned_stem.split_once(" - ") {
        let a = author.trim();
        let t = title.trim();
        if !a.is_empty() && !t.is_empty() {
            return (Some(a.to_string()), Some(t.to_string()));
        }
    }

    (None, None)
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
            .map_err(|e| DomainError::ExtractionError(format!("Metadata extraction task failed: {e}")))?
    }

}

fn extract_pdf_metadata(file_path: &Path) -> Result<ExtractedMetadata, DomainError> {
    let bytes = std::fs::read(file_path).map_err(|e| {
        DomainError::ExtractionError(format!(
            "Failed to read PDF file '{}': {e}",
            file_path.display()
        ))
    })?;

    if bytes.len() < 5 || !bytes[..1024.min(bytes.len())].windows(5).any(|w| w == b"%PDF-") {
        return Err(DomainError::ExtractionError(format!(
            "File '{}' is not a valid PDF: missing '%PDF-' header",
            file_path.display()
        )));
    }

    let (xmp_title, xmp_author, xmp_desc) = extract_xmp_metadata(&bytes);
    let pdf_title = extract_pdf_info_entry(&bytes, b"/Title".as_slice());
    let pdf_author = extract_pdf_info_entry(&bytes, b"/Author".as_slice());
    let pdf_desc = extract_pdf_info_entry(&bytes, b"/Subject".as_slice());
    let (fn_author, fn_title) = parse_filename_metadata(file_path);

    let title = pdf_title
        .or(xmp_title)
        .or(fn_title)
        .filter(|s| !s.trim().is_empty());

    let author = pdf_author
        .or(xmp_author)
        .or(fn_author)
        .filter(|s| !s.trim().is_empty());

    let description = pdf_desc.or(xmp_desc).filter(|s| !s.trim().is_empty());

    match (title, author) {
        (Some(title), Some(author)) => Ok(ExtractedMetadata {
            title,
            author,
            description,
            cover_image: None,
        }),
        _ => Err(DomainError::ExtractionError(format!(
            "Cannot extract metadata from PDF '{}': missing title or author in embedded metadata and filename does not match 'Author - Title.pdf' format",
            file_path.display()
        ))),
    }
}
