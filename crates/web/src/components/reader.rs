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
    let initial_chapter_url = if !is_pdf {
        format!("/api/books/{file_id}/chapter-html/{initial_page}")
    } else {
        stream_url.clone()
    };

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
                            <iframe src={stream_url} class="reader-viewer-frame" title="PDF Viewer"></iframe>
                        }.into_any()
                    } else {
                        view! {
                            <div id="epub-viewport" class="epub-viewport theme-dark">
                                <iframe
                                    id="epub-frame"
                                    src={initial_chapter_url}
                                    class="reader-viewer-frame"
                                    title="EPUB Reader"
                                    allow="fullscreen"
                                ></iframe>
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
                            var themeBtn = document.getElementById('theme-btn');
                            var zoomOutBtn = document.getElementById('zoom-out-btn');
                            var zoomInBtn = document.getElementById('zoom-in-btn');
                            var frame = document.getElementById('epub-frame');
                            var viewport = document.getElementById('epub-viewport');

                            var currentFontSize = 1.125;
                            var themes = ['theme-dark', 'theme-sepia', 'theme-light'];
                            var currentThemeIdx = 0;

                            function applyStylesToFrame() {{
                                if (!frame) return;
                                try {{
                                    var doc = frame.contentDocument || (frame.contentWindow && frame.contentWindow.document);
                                    if (!doc || !doc.documentElement) return;
                                    var theme = themes[currentThemeIdx];
                                    var bg = '#111318', fg = '#e2e2e9', link = '#a8c7fa';
                                    if (theme === 'theme-sepia') {{
                                        bg = '#f4ecd8'; fg = '#5b4636'; link = '#8b5e3c';
                                    }} else if (theme === 'theme-light') {{
                                        bg = '#fcfcfc'; fg = '#1a1a1a'; link = '#1a56db';
                                    }}
                                    doc.documentElement.style.setProperty('--reader-bg', bg);
                                    doc.documentElement.style.setProperty('--reader-fg', fg);
                                    doc.documentElement.style.setProperty('--reader-link', link);
                                    doc.documentElement.style.setProperty('--reader-font-size', currentFontSize + 'rem');

                                    var style = doc.getElementById('reader-injected-style');
                                    if (!style) {{
                                        style = doc.createElementNS('http://www.w3.org/1999/xhtml', 'style');
                                        style.id = 'reader-injected-style';
                                        if (doc.head) {{
                                            doc.head.appendChild(style);
                                        }} else {{
                                            doc.documentElement.appendChild(style);
                                        }}
                                    }}
                                    style.textContent = ':root {{ --reader-bg: ' + bg + ' !important; --reader-fg: ' + fg + ' !important; --reader-link: ' + link + ' !important; --reader-font-size: ' + currentFontSize + 'rem !important; }} html {{ background: ' + bg + ' !important; color: ' + fg + ' !important; }} body {{ background: ' + bg + ' !important; color: ' + fg + ' !important; font-size: ' + currentFontSize + 'rem !important; line-height: 1.75 !important; max-width: 50rem !important; margin: 0 auto !important; padding: 2rem 1.25rem 5rem 1.25rem !important; box-sizing: border-box !important; }} a {{ color: ' + link + ' !important; }}';

                                    doc.removeEventListener('keydown', handleKeyDown);
                                    doc.addEventListener('keydown', handleKeyDown);
                                    doc.removeEventListener('touchstart', handleTouchStart);
                                    doc.addEventListener('touchstart', handleTouchStart, {{ passive: true }});
                                    doc.removeEventListener('touchend', handleTouchEnd);
                                    doc.addEventListener('touchend', handleTouchEnd, {{ passive: true }});
                                }} catch (e) {{}}
                            }}

                            function loadChapter(page) {{
                                if (page < 0 || page >= totalPages) return;
                                currentPage = page;
                                if (frame) {{
                                    frame.style.opacity = '0.35';
                                    frame.src = '/api/books/' + fileId + '/chapter-html/' + page;
                                }}
                                if (chapterLabel) chapterLabel.textContent = (currentPage + 1) + ' / ' + totalPages;
                                if (chapterLabelBottom) chapterLabelBottom.textContent = (currentPage + 1) + ' / ' + totalPages;
                            }}

                            if (frame) {{
                                if (frame.contentDocument && (frame.contentDocument.readyState === 'complete' || frame.contentDocument.readyState === 'interactive')) {{
                                    applyStylesToFrame();
                                }}
                                frame.addEventListener('load', function() {{
                                    frame.style.opacity = '1';
                                    applyStylesToFrame();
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
                            function handleTouchStart(e) {{
                                if (e.changedTouches && e.changedTouches.length > 0) {{
                                    touchStartX = e.changedTouches[0].clientX;
                                    touchStartY = e.changedTouches[0].clientY;
                                }}
                            }}
                            function handleTouchEnd(e) {{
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
                            }}

                            function handleKeyDown(e) {{
                                if (e.key === 'ArrowLeft') {{
                                    if (currentPage > 0) loadChapter(currentPage - 1);
                                }} else if (e.key === 'ArrowRight') {{
                                    if (currentPage + 1 < totalPages) loadChapter(currentPage + 1);
                                }}
                            }}

                            window.addEventListener('keydown', handleKeyDown);
                            if (viewport) {{
                                viewport.addEventListener('touchstart', handleTouchStart, {{ passive: true }});
                                viewport.addEventListener('touchend', handleTouchEnd, {{ passive: true }});
                            }}

                            if (themeBtn && viewport) {{
                                themeBtn.addEventListener('click', function() {{
                                    viewport.classList.remove(themes[currentThemeIdx]);
                                    currentThemeIdx = (currentThemeIdx + 1) % themes.length;
                                    viewport.classList.add(themes[currentThemeIdx]);
                                    applyStylesToFrame();
                                }});
                            }}

                            if (zoomInBtn) {{
                                zoomInBtn.addEventListener('click', function() {{
                                    if (currentFontSize < 2.0) {{
                                        currentFontSize += 0.125;
                                        applyStylesToFrame();
                                    }}
                                }});
                            }}

                            if (zoomOutBtn) {{
                                zoomOutBtn.addEventListener('click', function() {{
                                    if (currentFontSize > 0.8) {{
                                        currentFontSize -= 0.125;
                                        applyStylesToFrame();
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
