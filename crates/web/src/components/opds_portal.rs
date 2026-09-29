use crate::assets::APP_CSS_PATH;
use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn OpdsPortalPage(
    books: Vec<BookSummary>,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    let book_items = books
        .into_iter()
        .map(|book| {
            let title = book.title.clone();
            let author = book.author_name.clone();
            let dl_buttons = book
                .file_ids
                .iter()
                .zip(book.formats.iter())
                .map(|(fid, fmt)| {
                    let dl_url = format!("/api/books/{fid}/download");
                    let label = fmt.to_string();
                    let aria = lang.download_book_in_format(&title, &label);
                    view! {
                        <a href={dl_url} class="btn btn-secondary btn-sm kindle-dl-btn" download aria-label={aria}>
                            <span aria-hidden="true">"📥 "</span>
                            {format!("{} {label}", lang.download())}
                        </a>
                    }
                })
                .collect::<Vec<_>>();

            view! {
                <div class="kindle-book-row">
                    <div class="kindle-book-info">
                        <span class="kindle-book-title">{title}</span>
                        <span class="kindle-book-author">{author}</span>
                    </div>
                    <div class="kindle-book-actions">
                        {dl_buttons}
                    </div>
                </div>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <!DOCTYPE html>
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{lang.opds_portal_page_title()}</title>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <style>
                    {r#"
                    body {
                        padding: 1rem;
                    }
                    .container {
                        max-width: 860px;
                        gap: 1.5rem;
                    }
                    header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.75rem 0;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                    }
                    .section-desc {
                        font-size: 0.95rem;
                        color: var(--md-sys-color-on-surface-variant);
                        margin-bottom: 1.25rem;
                    }
                    .steps-list {
                        list-style: none;
                        display: flex;
                        flex-direction: column;
                        gap: 0.85rem;
                        margin-bottom: 1.25rem;
                    }
                    .step-item {
                        display: flex;
                        gap: 0.75rem;
                        align-items: flex-start;
                        font-size: 0.95rem;
                    }
                    .step-num {
                        display: flex;
                        align-items: center;
                        justify-content: center;
                        width: 28px;
                        height: 28px;
                        border-radius: 50%;
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
                        font-weight: 700;
                        font-size: 0.85rem;
                        flex-shrink: 0;
                    }
                    .code-badge {
                        background: var(--md-sys-color-surface-container-high);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        padding: 0.2rem 0.5rem;
                        border-radius: 6px;
                        font-family: monospace;
                        font-size: 0.9rem;
                        color: var(--md-sys-color-primary);
                    }
                    .url-copy-row {
                        display: flex;
                        gap: 0.5rem;
                        align-items: center;
                        flex-wrap: wrap;
                        margin-top: 0.75rem;
                    }
                    .url-input {
                        flex: 1;
                        min-width: 260px;
                        min-height: 44px;
                        padding: 0.6rem 0.85rem;
                        border-radius: var(--md-sys-shape-corner-medium);
                        border: 1px solid var(--md-sys-color-outline-variant);
                        background: var(--md-sys-color-surface-container-high);
                        color: var(--md-sys-color-on-surface);
                        font-family: monospace;
                        font-size: 1rem;
                    }
                    .kindle-book-row {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.85rem 1rem;
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        gap: 1rem;
                        flex-wrap: wrap;
                    }
                    .kindle-book-row:last-child {
                        border-bottom: none;
                    }
                    .kindle-book-info {
                        display: flex;
                        flex-direction: column;
                        gap: 0.2rem;
                        min-width: 180px;
                        flex: 1;
                    }
                    .kindle-book-title {
                        font-weight: 700;
                        font-size: 1rem;
                        color: var(--md-sys-color-on-surface);
                    }
                    .kindle-book-author {
                        font-size: 0.85rem;
                        color: var(--md-sys-color-on-surface-variant);
                    }
                    .kindle-book-actions {
                        display: flex;
                        gap: 0.5rem;
                        flex-wrap: wrap;
                    }
                    .kindle-dl-btn {
                        min-height: 44px;
                    }
                    .copy-toast {
                        display: none;
                        color: #86efac;
                        font-size: 0.875rem;
                        font-weight: 600;
                        margin-left: 0.5rem;
                    }
                    @media (max-width: 600px) {
                        body {
                            padding: 0.5rem;
                        }
                        .kindle-book-row {
                            flex-direction: column;
                            align-items: stretch;
                        }
                        .kindle-book-actions {
                            width: 100%;
                        }
                        .kindle-dl-btn {
                            flex: 1;
                            width: 100%;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
                <div class="container">
                    <header>
                        <a href="/" class="brand">
                            <span aria-hidden="true">"📚"</span>
                            <span>"Ebook Server"</span>
                        </a>
                        <a href="/" class="btn btn-ghost" aria-label={lang.opds_back_to_catalog_aria()}>
                            <span aria-hidden="true">"← "</span>
                            <span>{lang.brand()}</span>
                        </a>
                    </header>

                    <main style="display: flex; flex-direction: column; gap: 1.5rem;">
                        <section class="section-card" style="border-left: 4px solid var(--md-sys-color-primary);">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📱"</span>
                                {lang.opds_kindle_guide_title()}
                            </h2>
                            <p class="section-desc">
                                {lang.opds_kindle_guide_intro()}
                            </p>
                            <div style="margin-bottom: 1.5rem;">
                                <h3 style="font-size: 1rem; font-weight: 700; margin-bottom: 0.5rem; color: var(--md-sys-color-primary);">
                                    {lang.opds_method_browser_title()}
                                </h3>
                                <ul class="steps-list">
                                    <li class="step-item">
                                        <span class="step-num">"1"</span>
                                        <span>{lang.opds_step_open_browser_prefix()}<strong style="color: var(--md-sys-color-on-surface);">{lang.opds_step_open_browser_emphasis()}</strong>{lang.opds_step_open_browser_suffix()}</span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"2"</span>
                                        <span>{lang.opds_step_type_address()}<code class="code-badge" id="kindle-addr-display">"http://.../opds"</code></span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"3"</span>
                                        <span>{lang.opds_step_download_prefix()}<strong style="color: var(--md-sys-color-primary);">{lang.download()}</strong>{lang.opds_step_download_suffix()}</span>
                                    </li>
                                </ul>
                            </div>
                            <div>
                                <h3 style="font-size: 1rem; font-weight: 700; margin-bottom: 0.5rem; color: var(--md-sys-color-primary);">
                                    {lang.opds_method_email_title()}
                                </h3>
                                <p class="section-desc" style="margin-bottom: 0;">
                                    {lang.opds_method_email_prefix()}<strong style="color: var(--md-sys-color-on-surface);">{format!("📱 {}", lang.send_to_device())}</strong>{lang.opds_method_email_middle()}<code class="code-badge">{lang.opds_kindle_address_example()}</code>{lang.opds_method_email_suffix()}
                                </p>
                            </div>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📡"</span>
                                {lang.opds_feed_title()}
                            </h2>
                            <p class="section-desc">
                                {lang.opds_feed_intro()}
                            </p>
                            <div class="url-copy-row">
                                <input
                                    type="text"
                                    id="opds-feed-url-input"
                                    class="url-input"
                                    readonly=true
                                    value="/opds?format=xml"
                                    aria-label={lang.opds_feed_url_aria()}
                                />
                                <button type="button" class="btn btn-primary" onclick="copyOpdsUrl(this)">
                                    <span aria-hidden="true">"📋 "</span>
                                    <span>{lang.opds_copy_feed_url()}</span>
                                </button>
                                <a href="/opds?format=xml" class="btn btn-secondary" title={lang.opds_raw_feed_hint()}>
                                    <span aria-hidden="true">"🔗 "</span>
                                    <span>{lang.opds_raw_feed()}</span>
                                </a>
                            </div>
                            <span id="copy-toast" class="copy-toast">{lang.opds_feed_url_copied()}</span>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📖"</span>
                                {lang.opds_available_books_title()}
                            </h2>
                            <p class="section-desc">
                                {lang.opds_available_books_intro()}
                            </p>
                            <div style="background: var(--md-sys-color-surface-container-high); border-radius: var(--md-sys-shape-corner-medium); overflow: hidden; border: 1px solid var(--md-sys-color-outline-variant);">
                                {book_items}
                            </div>
                        </section>
                    </main>
                </div>
                <script>
                    {r#"
                    (function() {
                        var curTheme = localStorage.getItem('calibre-theme') || 'dark';
                        if (curTheme !== 'dark') {
                            document.documentElement.setAttribute('data-theme', curTheme);
                        }
                        var fullUrl = window.location.origin + '/opds?format=xml';
                        var inp = document.getElementById('opds-feed-url-input');
                        if (inp) inp.value = fullUrl;
                        var kindleDisp = document.getElementById('kindle-addr-display');
                        if (kindleDisp) kindleDisp.textContent = window.location.origin + '/opds';
                    })();

                    function copyOpdsUrl(btn) {
                        var inp = document.getElementById('opds-feed-url-input');
                        if (!inp) return;
                        navigator.clipboard.writeText(inp.value).then(function() {
                            var toast = document.getElementById('copy-toast');
                            if (toast) {
                                toast.style.display = 'inline';
                                setTimeout(function() { toast.style.display = 'none'; }, 3000);
                            }
                        });
                    }
                    "#}
                </script>
            </body>
        </html>
    }
}
