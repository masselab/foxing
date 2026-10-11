use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::components::book_grid::BookGrid;
use crate::components::catalog_nav::{catalog_url, PagerState};
use crate::i18n::Language;
use domain::BookSummary;
use islands::{AddBookButton, AuthMenu, DevicePicker, SearchBar, SortOption, SortSelect, ThemeToggle, UploadDropzone};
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

    let label_all_text = lang.filter_all();
    let label_all = if active_format == "all" || active_format.is_empty() {
        format!("✓ {label_all_text}")
    } else {
        label_all_text.to_string()
    };
    let label_epub = if active_format == "epub" {
        "✓ EPUB"
    } else {
        "EPUB"
    };
    let label_pdf = if active_format == "pdf" {
        "✓ PDF"
    } else {
        "PDF"
    };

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
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{page_title}</title>
                <script src=THEME_INIT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
                <script type="module" src=ISLANDS_BOOT_PATH></script>
            </head>
            <body>
                <UploadDropzone lang=lang.island_lang() />
                <DevicePicker lang=lang.island_lang() />
                <div class="container container-catalog">
                    <header class="app-header">
                        <div class="brand-row">
                            <a href="/" class="brand-link" aria-label={if lang == Language::Fr { "Accueil Foxing" } else { "Foxing Home" }}>
                                <h1 class="brand">"📚 Foxing"</h1>
                            </a>
                        </div>
                        <div class="header-center">
                            <SearchBar initial_query=query.clone() lang=lang.island_lang() />
                        </div>
                        <div class="header-actions">
                            <AddBookButton
                                lang=lang.island_lang()
                                class="btn btn-primary btn-upload-trigger".to_string()
                                hint=Some(if lang == Language::Fr { "Formats acceptés : EPUB, PDF" } else { "Accepted formats: EPUB, PDF" }.to_string())
                            />
                            <a href="/settings/devices" class="btn btn-ghost btn-settings" aria-label={lang.settings()} title={lang.settings()}>
                                <span aria-hidden="true">"⚙️"</span>
                                <span>{lang.settings()}</span>
                            </a>
                            <a href="/opds/portal" class="btn btn-ghost btn-settings" aria-label={lang.ereader_kindle()} title={lang.ereader_kindle()}>
                                <span aria-hidden="true">"📖"</span>
                                <span>{lang.ereader_kindle()}</span>
                            </a>
                            <AuthMenu lang=lang.island_lang() />
                            <ThemeToggle lang=lang.island_lang() />
                            <a
                                href={format!("/set-language?lang={}&return_to=/", lang.toggle().as_str())}
                                class="btn btn-ghost btn-settings"
                                aria-label={if lang == Language::Fr { "Passer en Anglais" } else { "Switch to French" }}
                                title={if lang == Language::Fr { "Passer en Anglais" } else { "Switch to French" }}
                            >
                                <span aria-hidden="true">"🌐"</span>
                                <span>{lang.toggle_label()}</span>
                            </a>
                        </div>
                    </header>
                    <main>
                        <div class="catalog-controls">
                            <div class="filter-group" role="group" aria-label={lang.filter_format()}>
                                <span class="filter-label">{format!("{} :", lang.filter_format())}</span>
                                <div class="filter-chips">
                                    <a href={url_all} class={class_all} aria-label={lang.filter_all()}>{label_all}</a>
                                    <a href={url_epub} class={class_epub} aria-label={lang.format_only_aria("EPUB")}>{label_epub}</a>
                                    <a href={url_pdf} class={class_pdf} aria-label={lang.format_only_aria("PDF")}>{label_pdf}</a>
                                </div>
                            </div>
                            <div class="sort-group">
                                <label for="sort-select" class="sort-label">{format!("{} :", lang.sort_by())}</label>
                                <SortSelect aria_label=lang.sort_by().to_string() options=sort_options />

                            </div>
                        </div>
                        <BookGrid books=books query=query format_filter=current_format lang=lang pager=pager />
                    </main>
                    <footer>
                        <p>{lang.footer_text()}</p>
                    </footer>
                </div>
            </body>
        </html>
    }
}
