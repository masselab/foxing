use crate::assets::{APP_CSS_PATH, ISLANDS_BOOT_PATH};
use crate::i18n::Language;
use domain::{BookFile, BookFormat, BookSummary, EpubChapter};
use islands::EpubReader;
use leptos::prelude::*;

#[component]
pub fn ReaderPage(
    book: BookSummary,
    file: BookFile,
    initial_chapter: Option<EpubChapter>,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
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
                <title>{format!("{} • Calibre Reader", title)}</title>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <script type="module" src=ISLANDS_BOOT_PATH></script>
                <style>
                    {r#"
                    body {
                        height: 100vh;
                        overflow: hidden;
                        padding: 0;
                        line-height: normal;
                    }
                    .reader-header .btn, .reader-bottom-bar .btn {
                        padding: 0.4rem 0.75rem;
                    }
                    .reader-header .btn-ghost, .reader-bottom-bar .btn-ghost {
                        background: transparent;
                    }
                    .reader-header .btn-ghost:hover, .reader-bottom-bar .btn-ghost:hover {
                        background: var(--md-sys-color-surface-container-highest);
                    }
                    .reader-header {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.5rem 1rem;
                        background: var(--md-sys-color-surface-container-high);
                        border-bottom: 1px solid var(--md-sys-color-outline-variant);
                        flex-wrap: wrap;
                        gap: 0.5rem;
                        min-height: 56px;
                    }
                    .reader-title-group {
                        display: flex;
                        align-items: center;
                        gap: 0.75rem;
                        min-width: 0;
                        flex: 1;
                    }
                    .reader-heading {
                        min-width: 0;
                    }
                    .reader-book-title {
                        font-size: 1rem;
                        font-weight: 700;
                        white-space: nowrap;
                        overflow: hidden;
                        text-overflow: ellipsis;
                        max-width: 300px;
                    }
                    .reader-book-author {
                        font-size: 0.8rem;
                        color: var(--md-sys-color-on-surface-variant);
                        white-space: nowrap;
                        overflow: hidden;
                        text-overflow: ellipsis;
                        max-width: 250px;
                    }
                    .reader-controls {
                        display: flex;
                        align-items: center;
                        gap: 0.4rem;
                        flex-wrap: wrap;
                    }
                    .chapter-indicator {
                        font-size: 0.85rem;
                        font-weight: 600;
                        padding: 0 0.5rem;
                        color: var(--md-sys-color-on-surface-variant);
                    }
                    .reader-main {
                        flex: 1;
                        display: flex;
                        position: relative;
                        overflow: hidden;
                        width: 100%;
                        height: 100%;
                        min-height: 0;
                    }
                    .reader-viewer-frame {
                        width: 100%;
                        height: 100%;
                        border: none;
                        display: block;
                        background: transparent;
                        transition: opacity 0.2s ease-in-out;
                    }
                    .epub-viewport {
                        flex: 1;
                        display: flex;
                        justify-content: center;
                        align-items: stretch;
                        width: 100%;
                        height: 100%;
                        position: relative;
                        overflow: hidden;
                        transition: background-color 0.2s, color 0.2s;
                    }
                    .theme-dark {
                        background: #111318;
                    }
                    .theme-sepia {
                        background: #f4ecd8;
                    }
                    .theme-light {
                        background: #fcfcfc;
                    }
                    .reader-bottom-bar {
                        display: flex;
                        justify-content: space-between;
                        align-items: center;
                        padding: 0.5rem 1rem;
                        background: var(--md-sys-color-surface-container-high);
                        border-top: 1px solid var(--md-sys-color-outline-variant);
                        min-height: 56px;
                        gap: 0.75rem;
                    }
                    @media (min-width: 601px) {
                        .reader-bottom-bar {
                            display: none;
                        }
                    }
                    @media (max-width: 600px) {
                        .reader-book-title {
                            max-width: 140px;
                            font-size: 0.9rem;
                        }
                        .reader-book-author {
                            display: none;
                        }
                        .reader-header {
                            padding: 0.35rem 0.5rem;
                            gap: 0.35rem;
                        }
                        #prev-btn, #next-btn, #chapter-label {
                            display: none;
                        }
                        .btn-reader-back-text, .btn-reader-dl-text {
                            display: none;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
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
                        />
                    }.into_any()
                }}
            </body>
        </html>
    }
}
