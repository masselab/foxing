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
                <style>
                    {r#"
                    :root {
                        --md-sys-color-primary: #a8c7fa;
                        --md-sys-color-on-primary: #083063;
                        --md-sys-color-primary-container: #23477b;
                        --md-sys-color-on-primary-container: #d3e3fd;
                        --md-sys-color-surface: #111318;
                        --md-sys-color-surface-dim: #111318;
                        --md-sys-color-surface-bright: #37393e;
                        --md-sys-color-surface-container-lowest: #0c0e13;
                        --md-sys-color-surface-container-low: #191c20;
                        --md-sys-color-surface-container: #1d2024;
                        --md-sys-color-surface-container-high: #282a2f;
                        --md-sys-color-surface-container-highest: #33353a;
                        --md-sys-color-on-surface: #e2e2e9;
                        --md-sys-color-on-surface-variant: #c4c6d0;
                        --md-sys-color-outline: #8e9099;
                        --md-sys-color-outline-variant: #44474f;

                        --bg-primary: var(--md-sys-color-surface);
                        --bg-surface: var(--md-sys-color-surface-container-low);
                        --bg-surface-elevated: var(--md-sys-color-surface-container-high);
                        --border-subtle: var(--md-sys-color-outline-variant);
                        --border-default: var(--md-sys-color-outline);
                        --border-focus: var(--md-sys-color-primary);
                        --text-primary: var(--md-sys-color-on-surface);
                        --text-secondary: var(--md-sys-color-on-surface-variant);
                        --text-muted: var(--md-sys-color-outline);
                        --accent: var(--md-sys-color-primary);
                        --accent-hover: #b8d3ff;
                        --accent-subtle: rgba(168, 199, 250, 0.14);
                        --accent-border: rgba(168, 199, 250, 0.32);
                        --danger: #f87171;
                        --success: #4ade80;
                        --warning: #facc15;

                        --radius-sm: 8px;
                        --radius-md: 12px;
                        --radius-lg: 16px;
                        --radius-full: 9999px;
                        --font-sans: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
                    }

                    *, *::before, *::after {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }

                    body {
                        font-family: var(--font-sans);
                        background-color: var(--bg-primary);
                        color: var(--text-primary);
                        min-height: 100vh;
                        padding: 1.5rem 1rem;
                        line-height: 1.5;
                    }

                    .container {
                        max-width: 800px;
                        margin: 0 auto;
                        display: flex;
                        flex-direction: column;
                        gap: 1.5rem;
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

                    .header-actions {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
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

                    .settings-nav-tabs {
                        display: flex;
                        gap: 0.5rem;
                        border-bottom: 1px solid var(--border-subtle);
                        padding-bottom: 0.5rem;
                        overflow-x: auto;
                        -webkit-overflow-scrolling: touch;
                    }

                    .tab-item {
                        display: inline-flex;
                        align-items: center;
                        gap: 0.4rem;
                        padding: 0.6rem 1rem;
                        min-height: 44px;
                        border-radius: var(--radius-md);
                        color: var(--text-secondary);
                        text-decoration: none;
                        font-size: 0.9rem;
                        font-weight: 500;
                        white-space: nowrap;
                        transition: all 0.15s ease;
                    }

                    .tab-item:hover {
                        color: var(--text-primary);
                        background-color: var(--accent-subtle);
                    }

                    .tab-item.active {
                        color: var(--accent);
                        background-color: var(--accent-subtle);
                        border: 1px solid var(--accent-border);
                        font-weight: 600;
                    }

                    .alert {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        padding: 0.85rem 1.25rem;
                        border-radius: var(--radius-md);
                        font-size: 0.95rem;
                    }

                    .alert-success {
                        background-color: rgba(74, 222, 128, 0.1);
                        border: 1px solid rgba(74, 222, 128, 0.3);
                        color: var(--success);
                    }

                    .alert-error {
                        background-color: rgba(248, 113, 113, 0.1);
                        border: 1px solid rgba(248, 113, 113, 0.3);
                        color: var(--danger);
                    }

                    .section-card {
                        background-color: var(--bg-surface);
                        border: 1px solid var(--border-subtle);
                        border-radius: var(--radius-lg);
                        padding: 1.5rem;
                        display: flex;
                        flex-direction: column;
                        gap: 1.25rem;
                    }

                    .section-title {
                        font-size: 1.15rem;
                        font-weight: 600;
                        display: flex;
                        align-items: center;
                        gap: 0.5rem;
                    }

                    .section-desc {
                        font-size: 0.9rem;
                        color: var(--text-secondary);
                        margin-top: -0.5rem;
                    }

                    .form-group {
                        display: flex;
                        flex-direction: column;
                        gap: 0.5rem;
                    }

                    .form-group label {
                        font-size: 0.9rem;
                        font-weight: 500;
                        color: var(--text-primary);
                    }

                    .form-control {
                        width: 100%;
                        min-height: 44px;
                        padding: 0.6rem 0.9rem;
                        border-radius: var(--radius-md);
                        border: 1px solid var(--border-subtle);
                        background-color: var(--bg-primary);
                        color: var(--text-primary);
                        font-size: 1rem;
                        outline: none;
                        transition: border-color 0.15s ease;
                    }

                    .form-control:focus {
                        border-color: var(--border-focus);
                    }

                    .help-text {
                        font-size: 0.8rem;
                        color: var(--text-muted);
                    }

                    .btn {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        gap: 0.5rem;
                        min-height: 44px;
                        padding: 0.75rem 1.25rem;
                        border-radius: var(--radius-md);
                        font-size: 0.95rem;
                        font-weight: 600;
                        cursor: pointer;
                        border: none;
                        transition: all 0.15s ease;
                        text-decoration: none;
                    }

                    .btn-primary {
                        background-color: var(--accent);
                        color: var(--md-sys-color-on-primary);
                    }

                    .btn-primary:hover {
                        background-color: var(--accent-hover);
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
