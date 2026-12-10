use crate::i18n::Language;
use domain::PageAnchor;
use leptos::prelude::*;
use uuid::Uuid;

pub const CATALOG_PAGE_SIZE: u32 = 48;

fn encode_query_value(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            b' ' => encoded.push('+'),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

pub fn catalog_url(
    base: &str,
    query: Option<&str>,
    format: Option<&str>,
    sort: Option<&str>,
    page: u32,
) -> String {
    catalog_url_with_page_size(base, query, format, sort, page, None)
}

pub fn catalog_url_with_page_size(
    base: &str,
    query: Option<&str>,
    format: Option<&str>,
    sort: Option<&str>,
    page: u32,
    per_page: Option<u32>,
) -> String {
    anchored_catalog_url(base, query, format, sort, page, None, per_page)
}

fn anchored_catalog_url(
    base: &str,
    query: Option<&str>,
    format: Option<&str>,
    sort: Option<&str>,
    page: u32,
    anchor: Option<PageAnchor>,
    per_page: Option<u32>,
) -> String {
    let mut params = Vec::new();
    if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
        params.push(format!("q={}", encode_query_value(q)));
    }
    if let Some(f) = format.filter(|f| !f.trim().is_empty() && *f != "all") {
        params.push(format!("format={}", encode_query_value(f)));
    }
    if let Some(s) = sort.filter(|s| !s.trim().is_empty() && *s != "recent") {
        params.push(format!("sort={}", encode_query_value(s)));
    }
    if page > 1 {
        params.push(format!("page={page}"));
        params.extend(anchor.map(anchor_param));
    }
    if let Some(size) = per_page.filter(|size| *size != CATALOG_PAGE_SIZE) {
        params.push(format!("per_page={size}"));
    }
    if params.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", params.join("&"))
    }
}

pub fn anchor_param(anchor: PageAnchor) -> String {
    match anchor {
        PageAnchor::After(id) => format!("after={id}"),
        PageAnchor::Before(id) => format!("before={id}"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagerState {
    pub base: String,
    pub page: u32,
    pub page_count: u32,
    pub total: u64,
    pub query: Option<String>,
    pub format: Option<String>,
    pub sort: Option<String>,
    pub per_page: Option<u32>,
    pub first_id: Option<Uuid>,
    pub last_id: Option<Uuid>,
}

impl PagerState {
    pub fn link(&self, page: u32) -> String {
        catalog_url_with_page_size(
            &self.base,
            self.query.as_deref(),
            self.format.as_deref(),
            self.sort.as_deref(),
            page,
            self.per_page,
        )
    }

    fn anchored_link(&self, page: u32, anchor: Option<PageAnchor>) -> String {
        anchored_catalog_url(
            &self.base,
            self.query.as_deref(),
            self.format.as_deref(),
            self.sort.as_deref(),
            page,
            anchor,
            self.per_page,
        )
    }

    pub fn previous_link(&self) -> Option<String> {
        let previous = self.page.checked_sub(1).filter(|page| *page >= 1)?;
        let anchor = self
            .first_id
            .filter(|_| previous > 1)
            .map(PageAnchor::Before);
        Some(self.anchored_link(previous, anchor))
    }

    pub fn next_link(&self) -> Option<String> {
        let last_id = self.last_id.filter(|_| self.page < self.page_count)?;
        Some(self.anchored_link(self.page + 1, Some(PageAnchor::After(last_id))))
    }

    pub fn is_past_the_end(&self) -> bool {
        self.total > 0 && self.page > self.page_count
    }
}

pub const CATALOG_PAGER_ID: &str = "catalog-pager";

#[component]
pub fn CatalogPager(
    state: PagerState,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    if state.page_count <= 1 {
        return ().into_any();
    }
    let (previous_label, next_label, position) = match lang {
        Language::Fr => (
            "Précédent",
            "Suivant",
            format!(
                "Page {} sur {} · {} livres",
                state.page, state.page_count, state.total
            ),
        ),
        Language::En => (
            "Previous",
            "Next",
            format!(
                "Page {} of {} · {} books",
                state.page, state.page_count, state.total
            ),
        ),
    };
    let previous = state.previous_link().map(|href| {
        view! { <a class="btn btn-ghost pager-link" rel="prev" href=href>{format!("← {previous_label}")}</a> }
    });
    let next = state.next_link().map(|href| {
        view! { <a class="btn btn-ghost pager-link" rel="next" href=href>{format!("{next_label} →")}</a> }
    });
    view! {
        <nav id=CATALOG_PAGER_ID class="catalog-pager" aria-label="Pagination" tabindex="-1">
            {previous}
            <span class="pager-position" aria-current="page">{position}</span>
            {next}
        </nav>
    }
    .into_any()
}
