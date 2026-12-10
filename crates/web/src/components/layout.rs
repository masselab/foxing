use crate::components::book_grid::BookGrid;
use crate::components::catalog_nav::{catalog_url, PagerState};
use crate::components::form_notice::{CatalogNotice, ErrorNotice, SuccessNotice, UploadProblem};
use crate::components::page_shell::PageShell;
use crate::components::site_frame::{FrameWidth, SiteFrame};
use crate::components::site_header::NavSection;
use crate::i18n::Language;
use domain::BookSummary;
use islands::{
    AddBookButton, DevicePicker, SearchBar, SignedInUser, SortOption, SortSelect, UploadDropzone,
};
use leptos::prelude::*;

fn make_catalog_url(q: Option<&str>, format: Option<&str>, sort: Option<&str>) -> String {
    catalog_url("/", q, format, sort, 1)
}

#[component]
pub fn AppLayout(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
    #[prop(default = None)] current_format: Option<String>,
    #[prop(default = None)] current_sort: Option<String>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = None)] pager: Option<PagerState>,
    #[prop(default = "/".to_string())] return_to: String,
    #[prop(default = None)] signed_in: Option<SignedInUser>,
    #[prop(default = None)] upload_problem: Option<UploadProblem>,
    #[prop(default = None)] catalog_notice: Option<CatalogNotice>,
    #[prop(default = false)] can_delete: bool,
) -> impl IntoView {
    let active_format = current_format.as_deref().unwrap_or("all");
    let active_sort = current_sort.as_deref().unwrap_or("recent");

    let url_all = make_catalog_url(query.as_deref(), None, current_sort.as_deref());
    let url_epub = make_catalog_url(query.as_deref(), Some("epub"), current_sort.as_deref());
    let url_pdf = make_catalog_url(query.as_deref(), Some("pdf"), current_sort.as_deref());

    let class_all = if active_format == "all" || active_format.is_empty() {
        "chip active"
    } else {
        "chip"
    };
    let class_epub = if active_format == "epub" {
        "chip active"
    } else {
        "chip"
    };
    let class_pdf = if active_format == "pdf" {
        "chip active"
    } else {
        "chip"
    };

    let current_all = (active_format == "all" || active_format.is_empty()).then_some("true");
    let current_epub = (active_format == "epub").then_some("true");
    let current_pdf = (active_format == "pdf").then_some("true");

    let sort_choices = [
        ("recent", lang.sort_recent()),
        ("title_asc", lang.sort_title_asc()),
        ("title_desc", lang.sort_title_desc()),
        ("author_asc", lang.sort_author_asc()),
    ];
    let sort_options = sort_choices
        .into_iter()
        .map(|(code, label)| SortOption {
            value: make_catalog_url(query.as_deref(), current_format.as_deref(), Some(code)),
            label: label.to_string(),
            selected: active_sort == code,
        })
        .collect::<Vec<_>>();

    let page_title = if lang == Language::Fr {
        "Foxing • Bibliothèque"
    } else {
        "Foxing • Library"
    };

    view! {
        <PageShell lang=lang title=page_title.to_string()>
                <UploadDropzone lang=lang.island_lang() />
                <DevicePicker lang=lang.island_lang() />
                <SiteFrame lang=lang return_to=return_to width=FrameWidth::Wide active=NavSection::Library signed_in=signed_in>
                    <h1 class="page-title catalog-title">{lang.brand()}</h1>
                    <div class="catalog-toolbar">
                        <div class="catalog-search">
                            <SearchBar initial_query=query.clone() lang=lang.island_lang() />
                        </div>
                        <AddBookButton
                            lang=lang.island_lang()
                            class="btn btn-primary btn-upload-trigger".to_string()
                            hint=Some(if lang == Language::Fr { "Formats acceptés : EPUB, PDF" } else { "Accepted formats: EPUB, PDF" }.to_string())
                        />
                    </div>
                    <main>
                        {upload_problem.map(|problem| view! { <ErrorNotice message=lang.upload_problem(problem) /> })}
                        {catalog_notice.map(|notice| view! { <SuccessNotice message=lang.catalog_notice(notice).to_string() /> })}
                        <div class="catalog-controls">
                            <div class="filter-group" role="group" aria-label={lang.filter_format()}>
                                <span class="filter-label visually-hidden">{lang.filter_format_label()}</span>
                                <div class="filter-chips">
                                    <a href={url_all} class={class_all} aria-current=current_all>{lang.filter_all()}</a>
                                    <a href={url_epub} class={class_epub} aria-label={lang.format_only_aria("EPUB")} aria-current=current_epub>"EPUB"</a>
                                    <a href={url_pdf} class={class_pdf} aria-label={lang.format_only_aria("PDF")} aria-current=current_pdf>"PDF"</a>
                                </div>
                            </div>
                            <div class="sort-group">
                                <label for="sort-select" class="sort-label">{lang.sort_by_label()}</label>
                                <SortSelect aria_label=lang.sort_by().to_string() options=sort_options />

                            </div>
                        </div>
                        <BookGrid books=books query=query format_filter=current_format lang=lang pager=pager can_delete=can_delete />
                    </main>
                </SiteFrame>
        </PageShell>
    }
}
