use crate::assets::APP_CSS_PATH;
use crate::components::auth_modal::AuthModal;
use crate::components::device_picker_modal::DevicePickerModal;
use crate::components::layout_script::{CATALOG_PAGE_SCRIPT, THEME_BOOTSTRAP_SCRIPT};
use crate::components::book_grid::BookGrid;
use crate::components::catalog_nav::{catalog_url, PagerState};
use crate::components::search_bar::SearchBar;
use crate::i18n::Language;
use domain::BookSummary;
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

    let sort_url_recent = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("recent"));
    let sort_url_title_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_asc"));
    let sort_url_title_desc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("title_desc"));
    let sort_url_author_asc = make_catalog_url(query.as_deref(), current_format.as_deref(), Some("author_asc"));

    let page_title = if lang == Language::Fr {
        "Bibliothèque d'Ebooks • Material Design 3"
    } else {
        "Ebook Library • Material Design 3"
    };

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{page_title}</title>
                <script>{THEME_BOOTSTRAP_SCRIPT}</script>
                <link rel="stylesheet" href=APP_CSS_PATH />
            </head>
            <body>
                <div
                    id="upload-dropzone"
                    class="dropzone-overlay"
                    style="display: none;"
                    ondragover="event.preventDefault();"
                    ondragleave="if (event.target === this) this.style.display = 'none';"
                    ondrop="event.preventDefault(); this.style.display = 'none'; if (event.dataTransfer && event.dataTransfer.files.length > 0) { const inp = document.getElementById('hidden-file-input'); if (inp) { inp.files = event.dataTransfer.files; inp.form.submit(); } }"
                >
                    <div class="dropzone-modal">
                        <span class="dropzone-icon" aria-hidden="true">"📥"</span>
                        <h3 class="dropzone-title">{if lang == Language::Fr { "Déposez vos ebooks ici" } else { "Drop your ebooks here" }}</h3>
                        <p class="dropzone-desc">{if lang == Language::Fr { "Formats EPUB ou PDF acceptés • Importation automatique" } else { "EPUB or PDF formats accepted • Automatic import" }}</p>
                        <span class="dropzone-pill">{if lang == Language::Fr { "Relâchez pour ajouter à votre bibliothèque" } else { "Release to add to your library" }}</span>
                    </div>
                </div>
                <AuthModal lang=lang />
                <DevicePickerModal lang=lang />
                <div class="container container-catalog">
                    <header class="app-header">
                        <div class="brand-row">
                            <a href="/" class="brand-link" aria-label={if lang == Language::Fr { "Accueil Ebook Server" } else { "Ebook Server Home" }}>
                                <h1 class="brand">"📚 Ebook Server"</h1>
                            </a>
                        </div>
                        <div class="header-center">
                            <SearchBar initial_query=query.clone() lang=lang />
                        </div>
                        <div class="header-actions">
                            <form action="/api/books/upload" method="post" enctype="multipart/form-data" class="hidden-form">
                                <input
                                    type="file"
                                    id="hidden-file-input"
                                    name="file"
                                    accept=".epub,.pdf"
                                    required
                                    aria-label={if lang == Language::Fr { "Sélectionner un fichier ebook (EPUB ou PDF)" } else { "Select an ebook file (EPUB or PDF)" }}
                                    onchange="if (this.files && this.files.length > 0) this.form.submit()"
                                />
                            </form>
                            <button
                                type="button"
                                class="btn btn-primary btn-upload-trigger"
                                onclick="document.getElementById('hidden-file-input').click()"
                                aria-label={lang.add_book()}
                                title={if lang == Language::Fr { "Formats acceptés : EPUB, PDF" } else { "Accepted formats: EPUB, PDF" }}
                            >
                                <span aria-hidden="true">"＋"</span>
                                <span>{lang.add_book()}</span>
                            </button>
                            <a href="/settings/devices" class="btn btn-ghost btn-settings" aria-label={lang.settings()} title={lang.settings()}>
                                <span aria-hidden="true">"⚙️"</span>
                                <span>{lang.settings()}</span>
                            </a>
                            <a href="/opds" class="btn btn-ghost btn-settings" aria-label={lang.ereader_kindle()} title={lang.ereader_kindle()}>
                                <span aria-hidden="true">"📖"</span>
                                <span>{lang.ereader_kindle()}</span>
                            </a>
                            <button
                                type="button"
                                id="global-auth-btn"
                                class="btn btn-ghost btn-settings"
                                onclick="window.openAuthModal()"
                                aria-label={lang.login()}
                                title={lang.login()}
                            >
                                <span id="auth-btn-icon" aria-hidden="true">"👤"</span>
                                <span id="auth-btn-label">{lang.login()}</span>
                            </button>
                            <button
                                type="button"
                                id="global-theme-toggle"
                                class="btn btn-ghost btn-settings"
                                aria-label={lang.theme()}
                                title={lang.theme()}
                            >
                                <span id="theme-toggle-icon" aria-hidden="true">"🎨"</span>
                                <span id="theme-toggle-label">{lang.theme()}</span>
                            </button>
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
                                    <a href={url_epub} class={class_epub} aria-label="Format EPUB uniquement">{label_epub}</a>
                                    <a href={url_pdf} class={class_pdf} aria-label="Format PDF uniquement">{label_pdf}</a>
                                </div>
                            </div>
                            <div class="sort-group">
                                <label for="sort-select" class="sort-label">{format!("{} :", lang.sort_by())}</label>
                                <select
                                    id="sort-select"
                                    class="sort-select"
                                    aria-label={lang.sort_by()}
                                    onchange="window.location.href = this.value"
                                >
                                    <option value={sort_url_recent} selected={active_sort == "recent"}>{lang.sort_recent()}</option>
                                    <option value={sort_url_title_asc} selected={active_sort == "title_asc"}>{lang.sort_title_asc()}</option>
                                    <option value={sort_url_title_desc} selected={active_sort == "title_desc"}>{lang.sort_title_desc()}</option>
                                    <option value={sort_url_author_asc} selected={active_sort == "author_asc"}>{lang.sort_author_asc()}</option>
                                </select>
                            </div>
                        </div>
                        <BookGrid books=books query=query format_filter=current_format lang=lang pager=pager />
                    </main>
                    <footer>
                        <p>{lang.footer_text()}</p>
                    </footer>
                </div>
                <script>
                    {format!("window.__CALIBRE_LANG__ = '{}';", lang.as_str())}
                </script>
                <script>{CATALOG_PAGE_SCRIPT}</script>
            </body>
        </html>
    }
}
