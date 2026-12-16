use crate::reader_input::{turn_for_tap, PageTurn};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element};

const LAYOUT_STYLE_ID: &str = "foxing-paged-layout";
const OFFSET_STYLE_ID: &str = "foxing-paged-offset";

const PAGED_LAYOUT: &str = "\
:root { --foxing-gutter: max(2.5rem, 100vw - 46rem); }
html { height: 100% !important; overflow: hidden !important; }
body { box-sizing: border-box !important; width: 100vw !important; height: 100vh !important; max-width: none !important; margin: 0 !important; \
padding: 2rem calc(var(--foxing-gutter) / 2) !important; column-gap: var(--foxing-gutter) !important; \
column-width: calc(100vw - var(--foxing-gutter)) !important; column-fill: auto !important; overflow: visible !important; }
img, svg, figure, table { break-inside: avoid !important; }
img, svg { max-height: calc(100vh - 4rem) !important; }";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Paged,
    Scrolled,
}

impl Layout {
    pub fn code(self) -> &'static str {
        match self {
            Self::Paged => "paged",
            Self::Scrolled => "scrolled",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "paged" => Some(Self::Paged),
            "scrolled" => Some(Self::Scrolled),
            _ => None,
        }
    }
}

pub fn page_count(scroll_width: f64, page_width: f64) -> usize {
    if page_width <= 0.0 {
        return 1;
    }
    ((scroll_width / page_width).round() as usize).max(1)
}

pub fn page_holding(offset: f64, page_width: f64, pages: usize) -> usize {
    if page_width <= 0.0 || offset <= 0.0 {
        return 0;
    }
    ((offset / page_width).floor() as usize).min(pages.saturating_sub(1))
}

pub fn page_at_progress(progress: f64, pages: usize) -> usize {
    let last = pages.saturating_sub(1);
    ((progress.clamp(0.0, 1.0) * last as f64).round() as usize).min(last)
}

fn style_element(document: &Document, id: &str) -> Option<Element> {
    if let Some(existing) = document.get_element_by_id(id) {
        return Some(existing);
    }
    let style = document.create_element("style").ok()?;
    style.set_id(id);
    let parent = document
        .head()
        .map(Element::from)
        .or_else(|| document.document_element())?;
    parent.append_child(&style).ok()?;
    Some(style)
}

fn page_width(document: &Document) -> f64 {
    document
        .document_element()
        .map_or(0.0, |root| f64::from(root.client_width()))
}

fn frame_element(node: web_sys::Node) -> Option<Element> {
    (node.node_type() == web_sys::Node::ELEMENT_NODE).then(|| node.unchecked_into())
}

pub struct PagedChapter {
    document: Document,
}

impl PagedChapter {
    pub fn lay_out(document: Document) -> Option<Self> {
        style_element(&document, LAYOUT_STYLE_ID)?.set_text_content(Some(PAGED_LAYOUT));
        if let Some(root) = document.document_element() {
            root.set_scroll_left(0);
            root.set_scroll_top(0);
        }
        Some(Self { document })
    }

    pub fn current(document: Document) -> Self {
        Self { document }
    }

    pub fn pages(&self) -> usize {
        let width = page_width(&self.document);
        let scroll_width = self
            .document
            .document_element()
            .map_or(0.0, |root| f64::from(root.scroll_width()));
        page_count(scroll_width + self.current_offset(), width)
    }

    pub fn page_of_anchor(&self, anchor: &str) -> Option<usize> {
        let target = self.document.get_element_by_id(anchor)?;
        let offset = self.current_offset() + target.get_bounding_client_rect().left();
        Some(page_holding(
            offset,
            page_width(&self.document),
            self.pages(),
        ))
    }

    fn current_offset(&self) -> f64 {
        let body_left = self
            .document
            .body()
            .map_or(0.0, |body| body.get_bounding_client_rect().left());
        -body_left
    }

    pub fn show(&self, page: usize) {
        let offset = page as f64 * page_width(&self.document);
        if let Some(style) = style_element(&self.document, OFFSET_STYLE_ID) {
            style.set_text_content(Some(&format!(
                "body {{ transform: translateX(-{offset}px) !important; }}"
            )));
        }
        if let Some(root) = self.document.document_element() {
            root.set_scroll_left(0);
        }
    }

    pub fn tapped_turn(&self, event: &web_sys::MouseEvent) -> Option<PageTurn> {
        let on_link = event
            .target()
            .and_then(|target| frame_element(target.unchecked_into()))
            .and_then(|element| element.closest("a[href]").ok().flatten())
            .is_some();
        let selecting = self
            .document
            .get_selection()
            .ok()
            .flatten()
            .is_some_and(|selection| !selection.is_collapsed());
        if on_link || selecting {
            return None;
        }
        turn_for_tap(f64::from(event.client_x()), page_width(&self.document))
    }
}

const EXCERPT_BLOCKS: &str = "p, h1, h2, h3, h4, h5, h6, li, blockquote, dd, dt, figcaption";
const EXCERPT_CHARS: usize = 80;

pub fn excerpt(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let joined = words.join(" ");
    Some(match joined.char_indices().nth(EXCERPT_CHARS) {
        Some((cut, _)) => format!("{}…", joined[..cut].trim_end()),
        None => joined,
    })
}

pub fn visible_excerpt(document: &Document) -> Option<String> {
    let view = document.document_element()?;
    let (width, height) = (
        f64::from(view.client_width()),
        f64::from(view.client_height()),
    );
    let blocks = document.query_selector_all(EXCERPT_BLOCKS).ok()?;
    (0..blocks.length())
        .filter_map(|index| blocks.item(index))
        .filter_map(frame_element)
        .find_map(|block| {
            let rect = block.get_bounding_client_rect();
            let on_screen = rect.right() > 0.0
                && rect.left() < width
                && rect.bottom() > 0.0
                && rect.top() < height;
            on_screen
                .then(|| block.text_content())
                .flatten()
                .and_then(|text| excerpt(&text))
        })
}

pub fn scroll_progress(top: f64, height: f64, viewport: f64) -> f64 {
    let range = height - viewport;
    if range <= 0.0 {
        0.0
    } else {
        (top / range).clamp(0.0, 1.0)
    }
}

pub fn screen_count(height: f64, viewport: f64) -> usize {
    if viewport <= 0.0 {
        return 1;
    }
    ((height / viewport).ceil() as usize).max(1)
}

pub struct ScrolledChapter {
    root: Element,
}

impl ScrolledChapter {
    pub fn current(document: &Document) -> Option<Self> {
        let root = document
            .scrolling_element()
            .or_else(|| document.document_element())?;
        Some(Self { root })
    }

    fn extent(&self) -> (f64, f64, f64) {
        (
            f64::from(self.root.scroll_top()),
            f64::from(self.root.scroll_height()),
            f64::from(self.root.client_height()),
        )
    }

    pub fn progress(&self) -> f64 {
        let (top, height, viewport) = self.extent();
        scroll_progress(top, height, viewport)
    }

    pub fn screens(&self) -> usize {
        let (_, height, viewport) = self.extent();
        screen_count(height, viewport)
    }

    pub fn scroll_to(&self, progress: f64) {
        let (_, height, viewport) = self.extent();
        let top = (progress.clamp(0.0, 1.0) * (height - viewport).max(0.0)).round();
        self.root.set_scroll_top(top as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chapter_spans_as_many_pages_as_its_columns() {
        assert_eq!(page_count(3000.0, 1000.0), 3);
        assert_eq!(page_count(2999.6, 1000.0), 3);
        assert_eq!(page_count(400.0, 1000.0), 1);
        assert_eq!(page_count(1000.0, 0.0), 1);
    }

    #[test]
    fn an_anchor_falls_on_the_page_holding_its_column() {
        assert_eq!(page_holding(0.0, 800.0, 4), 0);
        assert_eq!(page_holding(1700.0, 800.0, 4), 2);
        assert_eq!(page_holding(9000.0, 800.0, 4), 3);
    }

    #[test]
    fn progress_survives_a_new_page_count() {
        assert_eq!(page_at_progress(0.5, 11), 5);
        assert_eq!(page_at_progress(1.0, 3), 2);
        assert_eq!(page_at_progress(0.0, 1), 0);
    }

    #[test]
    fn a_scrolled_chapter_measures_progress_between_its_top_and_its_last_screen() {
        assert_eq!(scroll_progress(0.0, 3000.0, 1000.0), 0.0);
        assert_eq!(scroll_progress(1000.0, 3000.0, 1000.0), 0.5);
        assert_eq!(scroll_progress(5000.0, 3000.0, 1000.0), 1.0);
        assert_eq!(scroll_progress(0.0, 800.0, 1000.0), 0.0);
        assert_eq!(screen_count(2500.0, 1000.0), 3);
        assert_eq!(screen_count(800.0, 1000.0), 1);
    }

    #[test]
    fn an_excerpt_keeps_the_first_words_of_a_block() {
        assert_eq!(
            excerpt("  Le  renard\n traversa "),
            Some("Le renard traversa".to_string())
        );
        assert_eq!(excerpt(" \n "), None);
        let long = "mot ".repeat(40);
        let cut = excerpt(&long).unwrap();
        assert!(cut.ends_with('…') && cut.chars().count() <= 81);
    }
}
