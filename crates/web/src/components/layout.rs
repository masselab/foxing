use crate::components::book_grid::BookGrid;
use crate::components::catalog_nav::{CatalogScope, PagerState, ScopeFilter, ShelfScope};
use crate::components::form_notice::{
    CatalogNotice, ErrorNotice, SuccessNotice, UploadReport, WarningNotice,
};
use crate::components::page_shell::PageShell;
use crate::components::site_frame::{FrameWidth, SiteFrame};
use crate::components::site_header::NavSection;
use crate::i18n::Language;
use domain::{BookSummary, LanguageCode, ShelfOwner, ShelfSummary};
use islands::{
    AddBookButton, DevicePicker, SearchBar, SignedInUser, SortOption, SortSelect, UploadDropzone,
};
use leptos::prelude::*;

#[component]
pub fn AppLayout(
    books: Vec<BookSummary>,
    #[prop(default = CatalogScope::default())] scope: CatalogScope,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = None)] pager: Option<PagerState>,
    #[prop(default = "/".to_string())] return_to: String,
    #[prop(default = None)] signed_in: Option<SignedInUser>,
    #[prop(default = None)] upload_report: Option<UploadReport>,
    #[prop(default = None)] catalog_notice: Option<CatalogNotice>,
    #[prop(default = false)] can_delete: bool,
    #[prop(default = Vec::new())] shelves: Vec<ShelfSummary>,
) -> impl IntoView {
    let shelf_picker = (!shelves.is_empty()).then(|| {
        let active = scope.shelf.as_ref().map(|shelf| shelf.id);
        let options = std::iter::once(SortOption {
            value: scope.with_shelf(None).url("/", 1),
            label: lang.all_shelves().to_string(),
            selected: active.is_none(),
            group: None,
        })
        .chain(shelves.into_iter().map(|summary| {
            let shelf = summary.shelf;
            SortOption {
                value: scope
                    .with_shelf(Some(ShelfScope {
                        id: shelf.id,
                        name: shelf.name.clone(),
                    }))
                    .url("/", 1),
                label: format!("{} ({})", shelf.name, summary.book_count),
                selected: active == Some(shelf.id),
                group: Some(lang.shelf_group(shelf.owner == ShelfOwner::Shared).to_string()),
            }
        }))
        .collect::<Vec<_>>();
        view! {
            <div class="sort-group shelf-group">
                <label for="shelf-select" class="sort-label">{lang.shelf_label()}</label>
                <SortSelect id="shelf-select".to_string() aria_label=lang.shelf_choice().to_string() options=options />
            </div>
        }
    });
    let active_format = scope.format.as_deref().unwrap_or("all");
    let active_sort = scope.sort.as_deref().unwrap_or("recent");

    let url_all = scope.with_format(None).url("/", 1);
    let url_epub = scope.with_format(Some("epub")).url("/", 1);
    let url_pdf = scope.with_format(Some("pdf")).url("/", 1);
    let active_filters = scope
        .active_filters()
        .into_iter()
        .filter(|(filter, _, _)| shelf_picker.is_none() || *filter != ScopeFilter::Shelf)
        .map(|(filter, value, cleared)| {
            let shown = match filter {
                ScopeFilter::Language => LanguageCode::parse(&value)
                    .map(|code| code.name().to_string())
                    .unwrap_or(value),
                _ => value,
            };
            let remove = lang.remove_filter_aria(&shown);
            view! {
                <a href=cleared.url("/", 1) class="chip active chip-removable" aria-label=remove>
                    {format!("{} : {shown}", lang.filter_label(filter))}
                    <span aria-hidden="true">" ×"</span>
                </a>
            }
        })
        .collect::<Vec<_>>();
    let filters_view = (!active_filters.is_empty()).then(|| {
        view! {
            <div class="active-filters" role="group" aria-label=lang.active_filters()>
                {active_filters}
            </div>
        }
    });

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

    let in_series = scope
        .series
        .as_deref()
        .is_some_and(|series| !series.trim().is_empty());
    let sort_choices = [
        ("recent", lang.sort_recent()),
        ("title_asc", lang.sort_title_asc()),
        ("title_desc", lang.sort_title_desc()),
        ("author_asc", lang.sort_author_asc()),
    ]
    .into_iter()
    .chain(in_series.then(|| ("series", lang.sort_series_index())));
    let sort_options = sort_choices
        .map(|(code, label)| SortOption {
            value: scope.with_sort(Some(code)).url("/", 1),
            label: label.to_string(),
            selected: active_sort == code,
            group: None,
        })
        .collect::<Vec<_>>();

    let page_title = if lang == Language::Fr {
        "Foxing • Bibliothèque"
    } else {
        "Foxing • Library"
    };

    let kept_params = scope
        .with_query(None)
        .params()
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect::<Vec<_>>();

    view! {
        <PageShell lang=lang title=page_title.to_string()>
                <UploadDropzone lang=lang.island_lang() />
                <DevicePicker lang=lang.island_lang() can_send_anywhere=can_delete />
                <SiteFrame lang=lang return_to=return_to width=FrameWidth::Wide active=NavSection::Library signed_in=signed_in>
                    <h1 class="page-title catalog-title">{lang.brand()}</h1>
                    <div class="catalog-toolbar">
                        <div class="catalog-search">
                            <SearchBar initial_query=scope.query.clone() kept_params=kept_params lang=lang.island_lang() />
                        </div>
                        <AddBookButton
                            lang=lang.island_lang()
                            class="btn btn-primary btn-upload-trigger".to_string()
                            hint=Some(if lang == Language::Fr { "Formats acceptés : EPUB, PDF" } else { "Accepted formats: EPUB, PDF" }.to_string())
                        />
                    </div>
                    <main id="main" tabindex="-1">
                        {upload_report.map(|report| upload_report_notices(lang, report))}
                        {catalog_notice.map(|notice| view! { <SuccessNotice message=lang.catalog_notice(notice).to_string() /> })}
                        {filters_view}
                        {shelf_picker}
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
                                <SortSelect id="sort-select".to_string() aria_label=lang.sort_by().to_string() options=sort_options />

                            </div>
                        </div>
                        <BookGrid books=books scope=scope.clone() lang=lang pager=pager can_delete=can_delete />
                    </main>
                </SiteFrame>
        </PageShell>
    }
}

fn upload_report_notices(lang: Language, report: UploadReport) -> impl IntoView {
    if let Some(problem) = report.single_failure() {
        return view! { <ErrorNotice message=lang.upload_problem(problem) /> }.into_any();
    }
    let added = report
        .added
        .filter(|count| *count > 0)
        .map(|count| view! { <SuccessNotice message=lang.books_added(count) /> });
    let refused = report
        .refused_counts()
        .into_iter()
        .map(
            |(problem, count)| view! { <ErrorNotice message=lang.files_refused(count, problem) /> },
        )
        .collect::<Vec<_>>();
    let to_check = (!report.to_check.is_empty())
        .then(|| view! { <WarningNotice message=lang.details_to_check(&report.to_check) /> });
    view! { {added} {to_check} {refused} }.into_any()
}
