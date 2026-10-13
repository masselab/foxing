use crate::i18n::Language;
use leptos::prelude::*;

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

    pub fn is_past_the_end(&self) -> bool {
        self.total > 0 && self.page > self.page_count
    }
}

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
    let previous = (state.page > 1).then(|| {
        let href = state.link(state.page - 1);
        view! { <a class="btn btn-ghost pager-link" rel="prev" href=href>{format!("← {previous_label}")}</a> }
    });
    let next = (state.page < state.page_count).then(|| {
        let href = state.link(state.page + 1);
        view! { <a class="btn btn-ghost pager-link" rel="next" href=href>{format!("{next_label} →")}</a> }
    });
    view! {
        <nav class="catalog-pager" aria-label="Pagination">
            {previous}
            <span class="pager-position" aria-current="page">{position}</span>
            {next}
        </nav>
    }
    .into_any()
}
