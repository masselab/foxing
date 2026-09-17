use crate::entities::BookFormat;
use crate::errors::DomainError;
use async_trait::async_trait;

#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub title: String,
    pub author: String,
    pub description: Option<String>,
    pub cover_image: Option<ExtractedCover>,
}

#[derive(Debug, Clone)]
pub struct ExtractedCover {
    pub data: Vec<u8>,
    pub mime_type: String,
    pub extension: String,
}

#[async_trait]
pub trait FormatExtractor: Send + Sync {
    fn supported_format(&self) -> BookFormat;
    async fn extract_from_path(&self, file_path: &std::path::Path) -> Result<ExtractedMetadata, DomainError>;
}

#[async_trait]
pub trait MetadataExtractorService: Send + Sync {
    async fn extract(&self, format: BookFormat, file_path: &std::path::Path) -> Result<ExtractedMetadata, DomainError>;
}

pub fn clean_html_description(raw: &str) -> String {
    let replaced_breaks = raw
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n\n")
        .replace("</div>", "\n");

    let mut inside_tag = false;
    let mut stripped = String::with_capacity(replaced_breaks.len());
    for ch in replaced_breaks.chars() {
        if ch == '<' {
            inside_tag = true;
        } else if ch == '>' {
            inside_tag = false;
        } else if !inside_tag {
            stripped.push(ch);
        }
    }

    let decoded = html_escape::decode_html_entities(&stripped).to_string();

    let mut lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let normalized_line = trimmed
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(normalized_line);
        } else if lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
            lines.push(String::new());
        }
    }

    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_html_description_strips_tags_and_decodes_entities() {
        let input = "<b>A highly personal love letter</b> <br><br><b>&ldquo;This intimate look&rdquo;&mdash;<i>Review</i></b>";
        let cleaned = clean_html_description(input);
        assert_eq!(
            cleaned,
            "A highly personal love letter\n\n“This intimate look”—Review"
        );
    }

    #[test]
    fn test_clean_html_description_handles_accents_and_combining_chars() {
        let input = "Me&#769;xico &eacute;t&eacute; Rick Marti&#769;nez";
        let cleaned = clean_html_description(input);
        assert_eq!(cleaned, "Me\u{301}xico été Rick Marti\u{301}nez");
    }

    #[test]
    fn test_clean_html_description_handles_empty_and_plain_text() {
        assert_eq!(clean_html_description(""), "");
        assert_eq!(clean_html_description("Just plain text"), "Just plain text");
    }
}
