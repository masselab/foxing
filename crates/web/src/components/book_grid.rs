use crate::components::book_card::BookCard;
use crate::components::catalog_nav::{CatalogPager, PagerState};
use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookGrid(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
    #[prop(default = None)] format_filter: Option<String>,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = None)] pager: Option<PagerState>,
) -> impl IntoView {
    let content = if books.is_empty() {
        if let Some(q) = query.filter(|q| !q.trim().is_empty()) {
            let desc = format!("{}{}{}", lang.empty_search_desc_prefix(), q, lang.empty_search_desc_suffix());
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"🔍"</span>
                    <h2>{lang.empty_search_title()}</h2>
                    <p>{desc}</p>
                    <div class="empty-actions">
                        <a href="/" class="btn btn-ghost btn-sm">{lang.reset_search()}</a>
                    </div>
                </div>
            }
            .into_any()
        } else if let Some(f) = format_filter.filter(|f| !f.trim().is_empty() && f != "all") {
            let format_title = if lang == Language::Fr { "Aucun ebook pour ce format" } else { "No ebooks for this format" };
            let format_desc = if lang == Language::Fr {
                format!("Aucun livre n'est actuellement disponible au format {}.", f.to_uppercase())
            } else {
                format!("No books currently available in {} format.", f.to_uppercase())
            };
            let show_all = if lang == Language::Fr { "Afficher tous les formats" } else { "Show all formats" };
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"📂"</span>
                    <h2>{format_title}</h2>
                    <p>{format_desc}</p>
                    <div class="empty-actions">
                        <a href="/" class="btn btn-ghost btn-sm">{show_all}</a>
                    </div>
                </div>
            }
            .into_any()
        } else {
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"📚"</span>
                    <h2>{lang.empty_library_title()}</h2>
                    <p>{lang.empty_library_desc()}</p>
                    <div class="empty-actions">
                        <button
                            type="button"
                            class="btn btn-primary"
                            onclick="document.getElementById('hidden-file-input').click()"
                            aria-label={lang.add_book()}
                        >
                            <span aria-hidden="true">"＋"</span>
                            {lang.add_book()}
                        </button>
                    </div>
                </div>
            }
            .into_any()
        }
    } else {
        let cards = books
            .into_iter()
            .map(|book| view! { <BookCard book=book lang=lang /> })
            .collect::<Vec<_>>();
        view! {
            <div class="book-grid">
                {cards}
            </div>
        }
        .into_any()
    };

    view! {
        <section id="catalog-section" class="catalog-section" aria-live="polite">
            {content}
            {pager.map(|state| view! { <CatalogPager state=state lang=lang /> })}
        </section>
    }
}
