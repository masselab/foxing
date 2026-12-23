use crate::i18n::Language;
use domain::PageAnchor;
use leptos::prelude::*;
use uuid::Uuid;

pub const CATALOG_PAGE_SIZE: u32 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeFilter {
    Author,
    Series,
    Tag,
    Language,
    Publisher,
    Shelf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfScope {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogScope {
    pub query: Option<String>,
    pub format: Option<String>,
    pub sort: Option<String>,
    pub author: Option<String>,
    pub series: Option<String>,
    pub tag: Option<String>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub shelf: Option<ShelfScope>,
}

impl CatalogScope {
    pub fn url(&self, base: &str, page: u32) -> String {
        self.anchored_url(base, page, None, None)
    }

    pub fn with_query(&self, query: Option<&str>) -> Self {
        Self {
            query: query.map(str::to_string),
            ..self.clone()
        }
    }

    pub fn with_format(&self, format: Option<&str>) -> Self {
        Self {
            format: format.map(str::to_string),
            ..self.clone()
        }
    }

    pub fn with_sort(&self, sort: Option<&str>) -> Self {
        Self {
            sort: sort.map(str::to_string),
            ..self.clone()
        }
    }

    pub fn with_shelf(&self, shelf: Option<ShelfScope>) -> Self {
        Self {
            shelf,
            ..self.clone()
        }
    }

    pub fn active_filters(&self) -> Vec<(ScopeFilter, String, Self)> {
        [
            (ScopeFilter::Author, &self.author),
            (ScopeFilter::Series, &self.series),
            (ScopeFilter::Tag, &self.tag),
            (ScopeFilter::Language, &self.language),
            (ScopeFilter::Publisher, &self.publisher),
        ]
        .into_iter()
        .filter_map(|(filter, value)| {
            let value = value.as_deref().map(str::trim).filter(|v| !v.is_empty())?;
            Some((filter, value.to_string(), self.without(filter)))
        })
        .chain(self.shelf.as_ref().map(|shelf| {
            (
                ScopeFilter::Shelf,
                shelf.name.clone(),
                self.without(ScopeFilter::Shelf),
            )
        }))
        .collect()
    }

    fn without(&self, filter: ScopeFilter) -> Self {
        let mut cleared = self.clone();
        match filter {
            ScopeFilter::Series => {
                cleared.series = None;
                if cleared.sort.as_deref() == Some("series") {
                    cleared.sort = None;
                }
            }
            ScopeFilter::Author => cleared.author = None,
            ScopeFilter::Tag => cleared.tag = None,
            ScopeFilter::Language => cleared.language = None,
            ScopeFilter::Publisher => cleared.publisher = None,
            ScopeFilter::Shelf => cleared.shelf = None,
        }
        cleared
    }

    pub fn params(&self) -> Vec<(&'static str, String)> {
        let shelf_id = self.shelf.as_ref().map(|shelf| shelf.id.to_string());
        [
            ("q", self.query.as_deref(), ""),
            ("format", self.format.as_deref(), "all"),
            ("sort", self.sort.as_deref(), "recent"),
            ("author", self.author.as_deref(), ""),
            ("series", self.series.as_deref(), ""),
            ("tag", self.tag.as_deref(), ""),
            ("language", self.language.as_deref(), ""),
            ("publisher", self.publisher.as_deref(), ""),
            ("shelf", shelf_id.as_deref(), ""),
        ]
        .into_iter()
        .filter_map(|(key, value, default)| {
            let value = value.map(str::trim).filter(|value| !value.is_empty())?;
            (value != default).then(|| (key, value.to_string()))
        })
        .collect()
    }

    fn anchored_url(
        &self,
        base: &str,
        page: u32,
        anchor: Option<PageAnchor>,
        per_page: Option<u32>,
    ) -> String {
        let mut params = self
            .params()
            .into_iter()
            .map(|(key, value)| {
                form_urlencoded::Serializer::new(String::new())
                    .append_pair(key, &value)
                    .finish()
            })
            .collect::<Vec<_>>();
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
    pub scope: CatalogScope,
    pub per_page: Option<u32>,
    pub first_id: Option<Uuid>,
    pub last_id: Option<Uuid>,
}

impl PagerState {
    pub fn link(&self, page: u32) -> String {
        self.scope
            .anchored_url(&self.base, page, None, self.per_page)
    }

    fn anchored_link(&self, page: u32, anchor: Option<PageAnchor>) -> String {
        self.scope
            .anchored_url(&self.base, page, anchor, self.per_page)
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
    #[prop(default = Language::default())] lang: Language,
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
