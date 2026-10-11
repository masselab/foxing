use crate::assets::{APP_CSS_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use domain::CalibreImportReport;
use leptos::prelude::*;

#[component]
pub fn ImportPage(
    lang: Language,
    status: Option<String>,
    error_msg: Option<String>,
    report: Option<CalibreImportReport>,
) -> impl IntoView {
    let brand_title = lang.import_title();

    let notification_view = if let Some(ref err) = error_msg {
        Some(view! {
            <div class="alert alert-error" role="alert">
                <span aria-hidden="true">"⚠️ "</span>
                <span>{err.clone()}</span>
            </div>
        }.into_any())
    } else {
        match status.as_deref() {
            Some("success") => Some(view! {
                <div class="alert alert-success" role="alert">
                    <span aria-hidden="true">"✅ "</span>
                    <span>{lang.import_status_success().to_string()}</span>
                </div>
            }.into_any()),
            Some("error") => Some(view! {
                <div class="alert alert-error" role="alert">
                    <span aria-hidden="true">"❌ "</span>
                    <span>{lang.import_status_error().to_string()}</span>
                </div>
            }.into_any()),
            _ => None,
        }
    };

    let report_view = report.map(|rep| {
        let error_items = rep.errors.into_iter().map(|err| {
            view! {
                <li class="error-item">{err}</li>
            }
        }).collect::<Vec<_>>();

        let errors_section = if error_items.is_empty() {
            view! {
                <div class="notice-box notice-success">
                    <span aria-hidden="true">"✨ "</span>
                    <span>{lang.import_no_errors()}</span>
                </div>
            }.into_any()
        } else {
            view! {
                <div class="notice-box notice-warning">
                    <h4 class="notice-title">
                        <span aria-hidden="true">"⚠️ "</span>
                        {lang.import_stat_errors()}
                    </h4>
                    <ul class="error-list">
                        {error_items}
                    </ul>
                </div>
            }.into_any()
        };

        view! {
            <section class="section-card report-card">
                <h2 class="section-title">
                    <span aria-hidden="true">"📊 "</span>
                    {lang.import_results_title()}
                </h2>

                <div class="stats-grid">
                    <div class="stat-card">
                        <span class="stat-number">{rep.books_imported}</span>
                        <span class="stat-label">{lang.import_stat_books()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.authors_imported}</span>
                        <span class="stat-label">{lang.import_stat_authors()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.files_imported}</span>
                        <span class="stat-label">{lang.import_stat_files()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.books_skipped}</span>
                        <span class="stat-label">{lang.import_stat_skipped()}</span>
                    </div>
                </div>

                {errors_section}
            </section>
        }
    });

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{format!("{brand_title} • {}", lang.settings())}</title>
                <script src=THEME_INIT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
            </head>
            <body class="import-page">
                <div class="container">
                    <header class="settings-header">
                        <h1>{brand_title}</h1>
                        <div class="header-actions">
                            <a href={format!("?lang={}", lang.toggle().as_str())} class="btn-lang" aria-label={lang.toggle_label()}>
                                <span aria-hidden="true">"🌐 "</span>
                                <span>{lang.toggle_label()}</span>
                            </a>
                            <a href="/" class="btn-back">
                                <span aria-hidden="true">"← "</span>
                                <span>{lang.reader_back()}</span>
                            </a>
                        </div>
                    </header>

                    <nav class="settings-nav-tabs" aria-label={lang.settings()}>
                        <a href="/settings/devices" class="tab-item">
                            <span aria-hidden="true">"📱 "</span>
                            <span>{lang.tab_devices()}</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item">
                            <span aria-hidden="true">"✉️ "</span>
                            <span>{lang.tab_smtp()}</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item">
                            <span aria-hidden="true">"🔌 "</span>
                            <span>{lang.tab_plugins()}</span>
                        </a>
                        <a href="/settings/import" class="tab-item active">
                            <span aria-hidden="true">"📚 "</span>
                            <span>{lang.tab_import()}</span>
                        </a>
                    </nav>

                    <main style="display: flex; flex-direction: column; gap: 1.5rem;">
                        {notification_view}
                        {report_view}

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📁 "</span>
                                {lang.import_tab_path()}
                            </h2>
                            <p class="section-desc">{lang.import_desc()}</p>

                            <form action="/api/import/calibre/path" method="post" class="import-form">
                                <div class="form-group">
                                    <label for="import-path">{lang.import_path_label()}</label>
                                    <input
                                        type="text"
                                        id="import-path"
                                        name="path"
                                        required
                                        placeholder={lang.import_path_placeholder()}
                                        class="form-control"
                                    />
                                    <p class="help-text">{lang.import_path_help()}</p>
                                </div>

                                <div style="margin-top: 1rem;">
                                    <button type="submit" class="btn btn-primary">
                                        <span aria-hidden="true">"🚀 "</span>
                                        <span>{lang.import_btn_path()}</span>
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📦 "</span>
                                {lang.import_tab_upload()}
                            </h2>
                            <p class="section-desc">{lang.import_file_label()}</p>

                            <form action="/api/import/calibre/upload" method="post" enctype="multipart/form-data" class="import-form">
                                <div class="form-group">
                                    <input
                                        type="file"
                                        id="import-file"
                                        name="file"
                                        accept=".db,.zip"
                                        required
                                        class="form-control"
                                        style="padding: 0.5rem;"
                                    />
                                </div>

                                <div style="margin-top: 1rem;">
                                    <button type="submit" class="btn btn-primary">
                                        <span aria-hidden="true">"📤 "</span>
                                        <span>{lang.import_btn_file()}</span>
                                    </button>
                                </div>
                            </form>
                        </section>
                    </main>
                </div>
            </body>
        </html>
    }
}
