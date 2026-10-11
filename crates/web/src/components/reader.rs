use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH};
use crate::i18n::Language;
use domain::{BookFile, BookFormat, BookSummary, EpubChapter};
use islands::EpubReader;
use crate::components::language_switch::{language_switch_href, LanguageSwitch};
use leptos::prelude::*;

#[component]
pub fn ReaderPage(
    book: BookSummary,
    file: BookFile,
    initial_chapter: Option<EpubChapter>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/".to_string())] return_to: String,
) -> impl IntoView {
    let language_href = language_switch_href(lang, &return_to);
    let title = book.title.clone();
    let author = book.author_name.clone();
    let file_id = file.id;
    let is_pdf = file.format == BookFormat::Pdf;
    let stream_url = format!("/api/books/{file_id}/stream");
    let download_url = format!("/api/books/{file_id}/download");

    let initial_page = initial_chapter.as_ref().map(|c| c.page_index).unwrap_or(0);
    let total_pages = initial_chapter.as_ref().map(|c| c.total_pages).unwrap_or(1);

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{format!("{} • Foxing Reader", title)}</title>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
                <script type="module" src=ISLANDS_BOOT_PATH></script>
            </head>
            <body class="reader-page">
                {if is_pdf {
                    view! {
                        <header class="reader-header">
                            <div class="reader-title-group">
                                <a href="/" class="btn btn-ghost" aria-label={lang.reader_back()}>
                                    <span aria-hidden="true">"← "</span>
                                    <span class="btn-reader-back-text">{lang.reader_back()}</span>
                                </a>
                                <div class="reader-heading">
                                    <h1 class="reader-book-title">{title.clone()}</h1>
                                    <p class="reader-book-author">{author.clone()}</p>
                                </div>
                            </div>
                            <div class="reader-controls">
                                <span class="chapter-indicator">"PDF"</span>
                                <LanguageSwitch lang=lang return_to=return_to.clone() class="btn btn-ghost" />
                                <a href={download_url.clone()} class="btn btn-primary" download aria-label={lang.download()}>
                                    <span aria-hidden="true">"📥"</span>
                                    <span class="btn-reader-dl-text">{format!(" {}", lang.download())}</span>
                                </a>
                            </div>
                        </header>
                        <main class="reader-main">
                            <iframe src={stream_url.clone()} class="reader-viewer-frame" title="PDF Viewer"></iframe>
                        </main>
                    }.into_any()
                } else {
                    view! {
                        <EpubReader
                            file_id=file_id.to_string()
                            initial_page=initial_page
                            total_pages=total_pages
                            title=title.clone()
                            author=author.clone()
                            lang=lang.island_lang()
                            language_href=language_href.clone()
                        />
                    }.into_any()
                }}
            </body>
        </html>
    }
}
