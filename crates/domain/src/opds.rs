use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsLink {
    pub href: String,
    pub rel: String,
    pub mime_type: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsEntry {
    pub id: String,
    pub title: String,
    pub updated: DateTime<Utc>,
    pub authors: Vec<String>,
    pub contributors: Vec<String>,
    pub categories: Vec<String>,
    pub dublin_core: Vec<(DublinCoreTerm, String)>,
    pub summary: Option<String>,
    pub links: Vec<OpdsLink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DublinCoreTerm {
    Language,
    Publisher,
    Issued,
    Identifier,
}

impl DublinCoreTerm {
    fn element(self) -> &'static str {
        match self {
            Self::Language => "dc:language",
            Self::Publisher => "dc:publisher",
            Self::Issued => "dc:issued",
            Self::Identifier => "dc:identifier",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsPaging {
    pub total_results: u64,
    pub items_per_page: u32,
    pub start_index: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpdsFeed {
    pub id: String,
    pub title: String,
    pub updated: DateTime<Utc>,
    pub links: Vec<OpdsLink>,
    pub entries: Vec<OpdsEntry>,
    pub paging: Option<OpdsPaging>,
}

fn is_xml_char(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..
    )
}

fn escape_xml(s: &str) -> String {
    let mut escaped = String::with_capacity(s.len());
    for c in s.chars().filter(|c| is_xml_char(*c)) {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

impl OpdsFeed {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            updated: Utc::now(),
            links: Vec::new(),
            entries: Vec::new(),
            paging: None,
        }
    }

    pub fn to_xml(&self) -> String {
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
        xml.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\" xmlns:opds=\"http://opds-spec.org/2010/catalog\" xmlns:dc=\"http://purl.org/dc/terms/\"");
        if self.paging.is_some() {
            xml.push_str(" xmlns:opensearch=\"http://a9.com/-/spec/opensearch/1.1/\"");
        }
        xml.push_str(">\n");
        xml.push_str(&format!("  <id>{}</id>\n", escape_xml(&self.id)));
        xml.push_str(&format!("  <title>{}</title>\n", escape_xml(&self.title)));
        xml.push_str(&format!(
            "  <updated>{}</updated>\n",
            self.updated.to_rfc3339()
        ));
        xml.push_str("  <author><name>Foxing</name></author>\n");
        if let Some(paging) = &self.paging {
            xml.push_str(&format!(
                "  <opensearch:totalResults>{}</opensearch:totalResults>\n  <opensearch:itemsPerPage>{}</opensearch:itemsPerPage>\n  <opensearch:startIndex>{}</opensearch:startIndex>\n",
                paging.total_results, paging.items_per_page, paging.start_index
            ));
        }

        for link in &self.links {
            let title_attr = match &link.title {
                Some(t) => format!(" title=\"{}\"", escape_xml(t)),
                None => String::new(),
            };
            xml.push_str(&format!(
                "  <link rel=\"{}\" href=\"{}\" type=\"{}\"{}/>\n",
                escape_xml(&link.rel),
                escape_xml(&link.href),
                escape_xml(&link.mime_type),
                title_attr
            ));
        }

        for entry in &self.entries {
            xml.push_str("  <entry>\n");
            xml.push_str(&format!(
                "    <title>{}</title>\n",
                escape_xml(&entry.title)
            ));
            xml.push_str(&format!("    <id>{}</id>\n", escape_xml(&entry.id)));
            xml.push_str(&format!(
                "    <updated>{}</updated>\n",
                entry.updated.to_rfc3339()
            ));
            for author in &entry.authors {
                xml.push_str(&format!(
                    "    <author><name>{}</name></author>\n",
                    escape_xml(author)
                ));
            }
            for contributor in &entry.contributors {
                xml.push_str(&format!(
                    "    <contributor><name>{}</name></contributor>\n",
                    escape_xml(contributor)
                ));
            }
            for (term, value) in &entry.dublin_core {
                xml.push_str(&format!(
                    "    <{element}>{}</{element}>\n",
                    escape_xml(value),
                    element = term.element()
                ));
            }
            for category in &entry.categories {
                xml.push_str(&format!(
                    "    <category term=\"{0}\" label=\"{0}\"/>\n",
                    escape_xml(category)
                ));
            }
            if let Some(summary) = &entry.summary {
                xml.push_str(&format!("    <summary>{}</summary>\n", escape_xml(summary)));
            }
            for link in &entry.links {
                let title_attr = match &link.title {
                    Some(t) => format!(" title=\"{}\"", escape_xml(t)),
                    None => String::new(),
                };
                xml.push_str(&format!(
                    "    <link rel=\"{}\" href=\"{}\" type=\"{}\"{}/>\n",
                    escape_xml(&link.rel),
                    escape_xml(&link.href),
                    escape_xml(&link.mime_type),
                    title_attr
                ));
            }
            xml.push_str("  </entry>\n");
        }

        xml.push_str("</feed>\n");
        xml
    }
}
