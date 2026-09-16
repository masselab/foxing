use crate::i18n::Language;
use domain::{BookFile, BookFormat, BookSummary, EpubChapter};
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
    let initial_content = initial_chapter
        .map(|c| c.html_content)
        .unwrap_or_else(|| "<p>Chargement...</p>".to_string());

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{format!("{} • Calibre Reader", title)}</title>
                <style>
                    {r#"
                    :root {
                        --md-sys-color-primary: #a8c7fa;
                        --md-sys-color-on-primary: #083063;
                        --md-sys-color-surface: #111318;
                        --md-sys-color-surface-container-lowest: #0c0e13;
                        --md-sys-color-surface-container-low: #191c20;
                        --md-sys-color-surface-container: #1d2024;
                        --md-sys-color-surface-container-high: #282a2f;
                        --md-sys-color-surface-container-highest: #33353a;
                        --md-sys-color-on-surface: #e2e2e9;
                        --md-sys-color-on-surface-variant: #c4c6d0;
                        --md-sys-color-outline: #8e9099;
                        --md-sys-color-outline-variant: #44474f;
                        --md-sys-color-secondary-container: #33435c;
                        --md-sys-color-on-secondary-container: #d2e4ff;

                        --bg-primary: var(--md-sys-color-surface);
                        --bg-surface: var(--md-sys-color-surface-container-low);
                        --accent: var(--md-sys-color-primary);
                        --radius-md: 12px;
                        --radius-lg: 16px;
                        --radius-full: 9999px;
                        --elevation-1: 0 1px 3px 1px rgba(0, 0, 0, 0.15);
                    }

                    * {
                        box-sizing: border-box;
                        margin: 0;
                        padding: 0;
                    }

                    body {
                        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
                        background: var(--md-sys-color-surface);
                        color: var(--md-sys-color-on-surface);
                        display: flex;
                        flex-direction: column;
                        height: 100vh;
                        overflow: hidden;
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

                    .btn {
                        display: inline-flex;
                        align-items: center;
                        justify-content: center;
                        font-family: inherit;
                        font-size: 0.875rem;
                        font-weight: 600;
                        padding: 0.4rem 0.75rem;
                        border-radius: var(--radius-full);
                        border: none;
                        cursor: pointer;
                        text-decoration: none;
                        min-height: 44px;
                        transition: background-color 0.15s, color 0.15s;
                    }

                    .btn-ghost {
                        background: transparent;
                        color: var(--md-sys-color-on-surface);
                        border: 1px solid var(--md-sys-color-outline-variant);
                    }

                    .btn-ghost:hover {
                        background: var(--md-sys-color-surface-container-highest);
                        color: var(--md-sys-color-primary);
                    }

                    .btn-primary {
                        background: var(--md-sys-color-primary);
                        color: var(--md-sys-color-on-primary);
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
                    }

                    .pdf-viewer-frame {
                        width: 100%;
                        height: 100%;
                        border: none;
                    }

                    .epub-viewport {
                        flex: 1;
                        overflow-y: auto;
                        display: flex;
                        justify-content: center;
                        padding: 2rem 1rem 4rem 1rem;
                        transition: background-color 0.2s, color 0.2s;
                    }

                    .theme-dark {
                        background: #111318;
                        color: #e2e2e9;
                    }

                    .theme-sepia {
                        background: #f4ecd8;
                        color: #5b4636;
                    }

                    .theme-light {
                        background: #fcfcfc;
                        color: #1a1a1a;
                    }

                    .epub-article {
                        max-width: 65ch;
                        width: 100%;
                        line-height: 1.65;
                        font-size: 1.125rem;
                    }

                    .epub-article img {
                        max-width: 100%;
                        height: auto;
                        border-radius: var(--radius-md);
                        margin: 1rem 0;
                    }

                    .epub-article p {
                        margin-bottom: 1.25rem;
                        text-align: justify;
                    }

                    .epub-article h1, .epub-article h2, .epub-article h3 {
                        margin: 1.5rem 0 1rem 0;
                        line-height: 1.3;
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
                        .epub-viewport {
                            padding: 1rem 0.75rem 3.5rem 0.75rem;
                        }
                    }
                    "#}
                </style>
            </head>
            <body>
                <header class="reader-header">
                    <div class="reader-title-group">
                        <a href="/" class="btn btn-ghost" aria-label={lang.reader_back()}>
                            <span aria-hidden="true">"← "</span>
                            <span class="btn-reader-back-text">{lang.reader_back()}</span>
                        </a>
                        <div class="reader-heading">
                            <h1 class="reader-book-title">{title}</h1>
                            <p class="reader-book-author">{author}</p>
                        </div>
                    </div>
                    <div class="reader-controls">
                        {if !is_pdf {
                            view! {
                                <button type="button" id="prev-btn" class="btn btn-ghost" aria-label={lang.reader_prev()} title={lang.reader_prev()}>"←"</button>
                                <span id="chapter-label" class="chapter-indicator">{format!("{} / {}", initial_page + 1, total_pages)}</span>
                                <button type="button" id="next-btn" class="btn btn-ghost" aria-label={lang.reader_next()} title={lang.reader_next()}>"→"</button>
                                <button type="button" id="theme-btn" class="btn btn-ghost" aria-label="Theme" title="Theme">"🎨"</button>
                                <button type="button" id="zoom-out-btn" class="btn btn-ghost" aria-label="A-">"A-"</button>
                                <button type="button" id="zoom-in-btn" class="btn btn-ghost" aria-label="A+">"A+"</button>
                            }.into_any()
                        } else {
                            view! {
                                <span class="chapter-indicator">"PDF"</span>
                            }.into_any()
                        }}
                        <a href={download_url} class="btn btn-primary" download aria-label={lang.download()}>
                            <span aria-hidden="true">"📥"</span>
                            <span class="btn-reader-dl-text">{format!(" {}", lang.download())}</span>
                        </a>
                    </div>
                </header>
                <main class="reader-main">
                    {if is_pdf {
                        view! {
                            <iframe src={stream_url} class="pdf-viewer-frame" title="PDF Viewer"></iframe>
                        }.into_any()
                    } else {
                        view! {
                            <div id="epub-viewport" class="epub-viewport theme-dark">
                                <article id="epub-article" class="epub-article" inner_html=initial_content></article>
                            </div>
                        }.into_any()
                    }}
                </main>
                {(!is_pdf).then(|| {
                    view! {
                        <nav class="reader-bottom-bar" aria-label="Navigation">
                            <button type="button" id="prev-bottom-btn" class="btn btn-ghost" aria-label={lang.reader_prev()} style="min-height: 44px; padding: 0.5rem 1rem; flex: 1;">
                                <span aria-hidden="true">"← "</span>
                                {lang.reader_prev()}
                            </button>
                            <span id="chapter-label-bottom" class="chapter-indicator" style="white-space: nowrap;">{format!("{} / {}", initial_page + 1, total_pages)}</span>
                            <button type="button" id="next-bottom-btn" class="btn btn-primary" aria-label={lang.reader_next()} style="min-height: 44px; padding: 0.5rem 1rem; flex: 1;">
                                {lang.reader_next()}
                                <span aria-hidden="true">" →"</span>
                            </button>
                        </nav>
                    }
                })}
                <script>
                    {format!(
                        r#"
                        (function() {{
                            var fileId = "{}";
                            var currentPage = {};
                            var totalPages = {};
                            var isPdf = {};
                            if (isPdf) return;

                            var prevBtn = document.getElementById('prev-btn');
                            var nextBtn = document.getElementById('next-btn');
                            var prevBottomBtn = document.getElementById('prev-bottom-btn');
                            var nextBottomBtn = document.getElementById('next-bottom-btn');
                            var chapterLabel = document.getElementById('chapter-label');
                            var chapterLabelBottom = document.getElementById('chapter-label-bottom');
                            var viewport = document.getElementById('epub-viewport');
                            var article = document.getElementById('epub-article');
                            var themeBtn = document.getElementById('theme-btn');
                            var zoomOutBtn = document.getElementById('zoom-out-btn');
                            var zoomInBtn = document.getElementById('zoom-in-btn');

                            var currentFontSize = 1.125;
                            var themes = ['theme-dark', 'theme-sepia', 'theme-light'];
                            var currentThemeIdx = 0;

                            function loadChapter(page) {{
                                if (page < 0 || page >= totalPages) return;
                                if (article) article.style.opacity = '0.4';

                                fetch('/api/books/' + fileId + '/chapter/' + page)
                                    .then(function(res) {{
                                        if (!res.ok) throw new Error('Failed to load chapter');
                                        return res.json();
                                    }})
                                    .then(function(data) {{
                                        currentPage = data.page_index;
                                        totalPages = data.total_pages;
                                        if (article) {{
                                            article.innerHTML = data.html_content;
                                            article.style.opacity = '1';
                                        }}
                                        if (viewport) viewport.scrollTop = 0;
                                        if (chapterLabel) chapterLabel.textContent = (currentPage + 1) + ' / ' + totalPages;
                                        if (chapterLabelBottom) chapterLabelBottom.textContent = (currentPage + 1) + ' / ' + totalPages;
                                    }})
                                    .catch(function() {{
                                        if (article) article.style.opacity = '1';
                                    }});
                            }}

                            if (prevBtn) {{
                                prevBtn.addEventListener('click', function() {{
                                    if (currentPage > 0) loadChapter(currentPage - 1);
                                }});
                            }}

                            if (prevBottomBtn) {{
                                prevBottomBtn.addEventListener('click', function() {{
                                    if (currentPage > 0) loadChapter(currentPage - 1);
                                }});
                            }}

                            if (nextBtn) {{
                                nextBtn.addEventListener('click', function() {{
                                    if (currentPage + 1 < totalPages) loadChapter(currentPage + 1);
                                }});
                            }}

                            if (nextBottomBtn) {{
                                nextBottomBtn.addEventListener('click', function() {{
                                    if (currentPage + 1 < totalPages) loadChapter(currentPage + 1);
                                }});
                            }}

                            var touchStartX = 0;
                            var touchStartY = 0;
                            if (viewport) {{
                                viewport.addEventListener('touchstart', function(e) {{
                                    if (e.changedTouches && e.changedTouches.length > 0) {{
                                        touchStartX = e.changedTouches[0].clientX;
                                        touchStartY = e.changedTouches[0].clientY;
                                    }}
                                }}, {{ passive: true }});

                                viewport.addEventListener('touchend', function(e) {{
                                    if (!e.changedTouches || e.changedTouches.length === 0) return;
                                    var diffX = e.changedTouches[0].clientX - touchStartX;
                                    var diffY = e.changedTouches[0].clientY - touchStartY;
                                    if (Math.abs(diffX) > 50 && Math.abs(diffX) > Math.abs(diffY) * 1.5) {{
                                        if (diffX < 0) {{
                                            if (currentPage + 1 < totalPages) loadChapter(currentPage + 1);
                                        }} else {{
                                            if (currentPage > 0) loadChapter(currentPage - 1);
                                        }}
                                    }}
                                }}, {{ passive: true }});
                            }}

                            window.addEventListener('keydown', function(e) {{
                                if (e.key === 'ArrowLeft') {{
                                    if (currentPage > 0) loadChapter(currentPage - 1);
                                }} else if (e.key === 'ArrowRight') {{
                                    if (currentPage + 1 < totalPages) loadChapter(currentPage + 1);
                                }}
                            }});

                            if (themeBtn && viewport) {{
                                themeBtn.addEventListener('click', function() {{
                                    viewport.classList.remove(themes[currentThemeIdx]);
                                    currentThemeIdx = (currentThemeIdx + 1) % themes.length;
                                    viewport.classList.add(themes[currentThemeIdx]);
                                }});
                            }}

                            if (zoomInBtn && article) {{
                                zoomInBtn.addEventListener('click', function() {{
                                    if (currentFontSize < 2.0) {{
                                        currentFontSize += 0.125;
                                        article.style.fontSize = currentFontSize + 'rem';
                                    }}
                                }});
                            }}

                            if (zoomOutBtn && article) {{
                                zoomOutBtn.addEventListener('click', function() {{
                                    if (currentFontSize > 0.8) {{
                                        currentFontSize -= 0.125;
                                        article.style.fontSize = currentFontSize + 'rem';
                                    }}
                                }});
                            }}
                        }})();
                        "#,
                        file_id, initial_page, total_pages, is_pdf
                    )}
                </script>
            </body>
        </html>
    }
}
