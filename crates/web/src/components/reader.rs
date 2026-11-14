use crate::components::page_shell::PageShell;
use crate::i18n::Language;
use domain::{BookFile, BookSummary};
use islands::{EpubReader, Icon, IconName};
use crate::components::language_switch::{language_switch_href, LanguageSwitch};
use leptos::prelude::*;

#[component]
pub fn ReaderPage(
    book: BookSummary,
    file: BookFile,
    epub_chapters: Option<usize>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/".to_string())] return_to: String,
) -> impl IntoView {
    let language_href = language_switch_href(lang, &return_to);
    let title = book.title.clone();
    let author = book.author_name.clone();
    let file_id = file.id;
    let stream_url = format!("/api/books/{file_id}/stream");
    let download_url = format!("/api/books/{file_id}/download");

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
                                    <span class="chapter-indicator">"PDF"</span>
                                    <LanguageSwitch lang=lang return_to=return_to.clone() class="btn btn-ghost" />
                                    <a href={download_url.clone()} class="btn btn-primary" download aria-label={lang.download()}>
                                        <Icon name=IconName::Download />
                                        <span class="btn-reader-dl-text">{format!(" {}", lang.download())}</span>
                                    </a>
                                </div>
                            </header>
                            <main class="reader-main">
                                <iframe src={stream_url.clone()} class="reader-viewer-frame" title="PDF Viewer"></iframe>
                            </main>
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
                            />
                        }.into_any()
                    }
                }}
        </PageShell>
    }
}
