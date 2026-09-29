use crate::assets::APP_CSS_PATH;
use crate::components::layout_script::THEME_BOOTSTRAP_SCRIPT;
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
                <script>{THEME_BOOTSTRAP_SCRIPT}</script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <style>
                    {r#"
                    .container {
                        max-width: 800px;
                        gap: 1.5rem;
                    }
                    .section-card {
                        display: flex;
                        flex-direction: column;
                        gap: 1.25rem;
                    }
                    .section-title {
                        margin-bottom: 0;
                    }
                    .alert {
                        margin-bottom: 0;
                    }
                    .settings-header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        flex-wrap: wrap;
                        gap: 1rem;
                    }
                    .settings-header h1 {
                        font-size: 1.4rem;
                        font-weight: 700;
                        color: var(--text-primary);
                    }
                    .btn-back, .btn-lang {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.4rem;
                        min-height: 44px;
                        padding: 0.5rem 1rem;
                        border-radius: var(--radius-full);
                        font-size: 0.9rem;
                        font-weight: 500;
                        text-decoration: none;
                        border: 1px solid var(--border-subtle);
                        background-color: var(--bg-surface-elevated);
                        color: var(--text-primary);
                        transition: all 0.15s ease;
                    }
                    .btn-back:hover, .btn-lang:hover {
                        border-color: var(--accent);
                        color: var(--accent);
                    }
                    .section-desc {
                        font-size: 0.9rem;
                        color: var(--text-secondary);
                        margin-top: -0.5rem;
                    }
                    .help-text {
                        font-size: 0.8rem;
                        color: var(--text-muted);
                    }
                    .stats-grid {
                        display: grid;
                        grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
                        gap: 1rem;
                    }
                    .stat-card {
                        background-color: var(--bg-surface-elevated);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-md);
                        padding: 1rem;
                        display: flex;
                        flex-direction: column;
                        align-items: center;
                        text-align: center;
                        gap: 0.25rem;
                    }
                    .stat-number {
                        font-size: 1.6rem;
                        font-weight: 700;
                        color: var(--accent);
                    }
                    .stat-label {
                        font-size: 0.8rem;
                        color: var(--text-secondary);
                    }
                    .notice-box {
                        border-radius: var(--radius-md);
                        padding: 1rem;
                        font-size: 0.875rem;
                    }
                    .notice-success {
                        background-color: rgba(74, 222, 128, 0.08);
                        border: 1px solid rgba(74, 222, 128, 0.2);
                        color: var(--success);
                    }
                    .notice-warning {
                        background-color: rgba(250, 204, 21, 0.08);
                        border: 1px solid rgba(250, 204, 21, 0.2);
                        color: var(--text-primary);
                    }
                    .notice-title {
                        font-weight: 600;
                        margin-bottom: 0.5rem;
                        display: flex;
                        align-items: center;
                        gap: 0.35rem;
                    }
                    .error-list {
                        list-style-type: disc;
                        padding-left: 1.25rem;
                        display: flex;
                        flex-direction: column;
                        gap: 0.25rem;
                        font-size: 0.825rem;
                        color: var(--text-secondary);
                        max-height: 200px;
                        overflow-y: auto;
                    }
                    .error-item {
                        word-break: break-word;
                    }
                    .spinner {
                        display: none;
                        width: 20px;
                        height: 20px;
                        border: 3px solid rgba(255, 255, 255, 0.3);
                        border-radius: 50%;
                        border-top-color: #fff;
                        animation: spin 1s ease-in-out infinite;
                    }
                    @keyframes spin {
                        to { transform: rotate(360deg); }
                    }
                    @media (max-width: 600px) {
                        .settings-header {
                            flex-direction: column;
                            align-items: flex-start;
                        }
                        .header-actions {
                            width: 100%;
                            justify-content: space-between;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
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
