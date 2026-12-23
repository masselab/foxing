use crate::components::language_switch::{language_switch_href, LanguageSwitch};
use crate::components::page_shell::PageShell;
use crate::i18n::Language;
use application::PDF_PAGE_WIDTHS;
use domain::{BookFile, BookSummary, PdfPageSize, TocEntry};
use islands::{
    author_or_none, BookmarkItem, EpubReader, Icon, IconName, PdfOutline, ReadingPlace, TocItem,
};
use leptos::prelude::*;

#[derive(Clone, Default)]
pub struct ReaderMemory {
    pub resume: Option<ReadingPlace>,
    pub bookmarks: Vec<BookmarkItem>,
}

#[component]
pub fn ReaderPage(
    book: BookSummary,
    file: BookFile,
    epub_chapters: Option<usize>,
    #[prop(default = None)] pdf_pages: Option<Vec<PdfPageSize>>,
    #[prop(default = Vec::new())] contents: Vec<TocEntry>,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = "/".to_string())] return_to: String,
    #[prop(default = None)] memory: Option<ReaderMemory>,
) -> impl IntoView {
    let track_reading = memory.is_some();
    let memory = memory.unwrap_or_default();
    let language_href = language_switch_href(lang, &return_to);
    let title = book.title.clone();
    let author = author_or_none(lang.island_lang(), &book.byline()).to_string();
    let file_id = file.id;
    let stream_url = format!("/api/books/{file_id}/stream");
    let download_url = format!("/api/books/{file_id}/download");
    let contents: Vec<TocItem> = contents.into_iter().map(toc_item).collect();
    let pdf_outline = (pdf_pages.is_some() && !contents.is_empty()).then(|| contents.clone());

    view! {
        <PageShell lang=lang title=format!("{} • Foxing Reader", title) body_class="reader-page">
                {match epub_chapters {
                    None => {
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
                                    {pdf_outline.clone().map(|items| view! { <PdfOutline items=items lang=lang.island_lang() /> })}
                                    <span class="chapter-indicator">"PDF"</span>
                                    <a href={stream_url.clone()} class="btn btn-ghost" target="_blank" rel="noopener" aria-label={lang.pdf_open_original()} title={lang.pdf_open_original()}>
                                        <Icon name=IconName::External />
                                    </a>
                                    <LanguageSwitch lang=lang return_to=return_to.clone() class="btn btn-ghost" />
                                    <a href={download_url.clone()} class="btn btn-primary" download aria-label={lang.download()}>
                                        <Icon name=IconName::Download />
                                        <span class="btn-reader-dl-text">{format!(" {}", lang.download())}</span>
                                    </a>
                                </div>
                            </header>
                            {match pdf_pages.clone() {
                                Some(pages) => view! { <PdfPages file_id=file_id.to_string() pages=pages lang=lang /> }.into_any(),
                                None => view! {
                                    <main id="main" tabindex="-1" class="reader-main">
                                        <iframe src={stream_url.clone()} class="reader-viewer-frame" title="PDF Viewer"></iframe>
                                    </main>
                                }.into_any(),
                            }}
                        }.into_any()
                    }
                    Some(total_pages) => {
                        view! {
                            <EpubReader
                                file_id=file_id.to_string()
                                initial_page=0
                                total_pages=total_pages
                                title=title.clone()
                                author=author.clone()
                                lang=lang.island_lang()
                                language_href=language_href.clone()
                                view_id=uuid::Uuid::new_v4().simple().to_string()
                                contents=contents.clone()
                                track_reading=track_reading
                                resume=memory.resume
                                bookmarks=memory.bookmarks.clone()
                            />
                        }.into_any()
                    }
                }}
        </PageShell>
    }
}

fn toc_item(entry: TocEntry) -> TocItem {
    TocItem {
        title: entry.title,
        depth: entry.depth,
        position: entry.position,
        anchor: entry.anchor,
    }
}

#[component]
fn PdfPages(file_id: String, pages: Vec<PdfPageSize>, lang: Language) -> impl IntoView {
    let total = pages.len();
    let page_views = pages
        .into_iter()
        .enumerate()
        .map(|(index, size)| {
            let source =
                |width: u32| format!("/api/books/{file_id}/pdf-page/{index}?width={width}");
            let srcset = PDF_PAGE_WIDTHS
                .iter()
                .map(|width| format!("{} {width}w", source(*width)))
                .collect::<Vec<_>>()
                .join(", ");
            let display_width = PDF_PAGE_WIDTHS[1];
            let display_height = (size.height / size.width * display_width as f32).round() as u32;
            view! {
                <img
                    id=format!("pdf-page-{}", index + 1)
                    class="pdf-page"
                    src=source(display_width)
                    srcset=srcset
                    sizes="(max-width: 960px) 100vw, 960px"
                    width=display_width
                    height=display_height
                    loading=if index < 2 { "eager" } else { "lazy" }
                    decoding="async"
                    alt=lang.pdf_page_alt(index + 1, total)
                />
            }
        })
        .collect_view();
    view! {
        <main id="main" tabindex="-1" class="reader-main pdf-scroller">
            <div class="pdf-pages">{page_views}</div>
        </main>
    }
}
