use crate::assets::{APP_CSS_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use islands::{KindleAddress, OpdsFeedUrl};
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
                <script src=THEME_INIT_PATH></script>
                <script type="module" src=ISLANDS_BOOT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
            </head>
            <body class="portal-page">
                <div class="container">
                    <header>
                        <a href="/" class="brand">
                            <span aria-hidden="true">"📚"</span>
                            <span>"Foxing"</span>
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
                                        <span>{lang.opds_step_type_address()}<KindleAddress /></span>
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
                            <OpdsFeedUrl
                                copy_label=lang.opds_copy_feed_url().to_string()
                                copied_label=lang.opds_feed_url_copied().to_string()
                                aria_label=lang.opds_feed_url_aria().to_string()
                                raw_label=lang.opds_raw_feed().to_string()
                                raw_hint=lang.opds_raw_feed_hint().to_string()
                            />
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
            </body>
        </html>
    }
}
