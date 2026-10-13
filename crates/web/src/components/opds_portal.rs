use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::components::catalog_nav::{CatalogPager, PagerState};
use crate::components::language_switch::LanguageSwitch;
use crate::i18n::Language;
use islands::{KindleAddress, OpdsFeedUrl};
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn OpdsPortalPage(
    books: Vec<BookSummary>,
    #[prop(default = None)] pager: Option<PagerState>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/kindle".to_string())] return_to: String,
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
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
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
                        <LanguageSwitch lang=lang return_to=return_to class="btn btn-ghost" />
                    </header>

                    <main class="page-main">
                        <section class="section-card section-card-accent">
                            <h2 class="section-title">
                                <span aria-hidden="true">"📱"</span>
                                {lang.opds_kindle_guide_title()}
                            </h2>
                            <p class="section-desc">
                                {lang.opds_kindle_guide_intro()}
                            </p>
                            <div class="portal-method">
                                <h3 class="portal-method-title">
                                    {lang.opds_method_browser_title()}
                                </h3>
                                <ul class="steps-list">
                                    <li class="step-item">
                                        <span class="step-num">"1"</span>
                                        <span>{lang.opds_step_open_browser_prefix()}<strong class="text-strong">{lang.opds_step_open_browser_emphasis()}</strong>{lang.opds_step_open_browser_suffix()}</span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"2"</span>
                                        <span>{lang.opds_step_type_address()}<KindleAddress /></span>
                                    </li>
                                    <li class="step-item">
                                        <span class="step-num">"3"</span>
                                        <span>{lang.opds_step_download_prefix()}<strong class="text-accent">{lang.download()}</strong>{lang.opds_step_download_suffix()}</span>
                                    </li>
                                </ul>
                            </div>
                            <div>
                                <h3 class="portal-method-title">
                                    {lang.opds_method_email_title()}
                                </h3>
                                <p class="section-desc section-desc-flush">
                                    {lang.opds_method_email_prefix()}<strong class="text-strong">{format!("📱 {}", lang.send_to_device())}</strong>{lang.opds_method_email_middle()}<code class="code-badge">{lang.opds_kindle_address_example()}</code>{lang.opds_method_email_suffix()}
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
                            <div class="kindle-book-list">
                                {book_items}
                            </div>
                            {pager.map(|state| view! { <CatalogPager state=state lang=lang /> })}
                        </section>
                    </main>
                </div>
            </body>
        </html>
    }
}
