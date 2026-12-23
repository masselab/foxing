use crate::components::book_card::BookCard;
use crate::components::catalog_nav::{CatalogPager, CatalogScope, PagerState, CATALOG_PAGER_ID};
use crate::i18n::Language;
use domain::BookSummary;
use islands::{AddBookButton, Icon, IconName};
use leptos::prelude::*;

#[component]
pub fn BookGrid(
    books: Vec<BookSummary>,
    #[prop(default = CatalogScope::default())] scope: CatalogScope,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = None)] pager: Option<PagerState>,
    #[prop(default = false)] can_delete: bool,
) -> impl IntoView {
    let past_the_end = pager
        .clone()
        .filter(|state| books.is_empty() && state.is_past_the_end());
    let shown_pager = pager.filter(|state| !state.is_past_the_end() && state.page_count > 1);
    let skip_link = shown_pager.as_ref().map(|_| {
        view! { <a href=format!("#{CATALOG_PAGER_ID}") class="btn btn-primary skip-to-pager">{lang.skip_to_pager()}</a> }
    });
    let content = if let Some(state) = past_the_end {
        let last_page = state.link(state.page_count);
        view! {
            <div class="empty-state" role="status" aria-live="polite">
                <span class="empty-icon"><Icon name=IconName::Info /></span>
                <h2>{lang.page_out_of_range_title()}</h2>
                <p>{lang.page_out_of_range_desc(state.page, state.page_count)}</p>
                <div class="empty-actions">
                    <a href=last_page class="btn btn-ghost btn-sm" rel="prev">{lang.page_out_of_range_back()}</a>
                </div>
            </div>
        }
        .into_any()
    } else if books.is_empty() {
        let searched = scope
            .query
            .clone()
            .filter(|text| !text.trim().is_empty())
            .or_else(|| {
                let (_, value, _) = scope.active_filters().into_iter().next()?;
                Some(value)
            });
        if let Some(q) = searched {
            let desc = format!(
                "{}{}{}",
                lang.empty_search_desc_prefix(),
                q,
                lang.empty_search_desc_suffix()
            );
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon"><Icon name=IconName::Search /></span>
                    <h2>{lang.empty_search_title()}</h2>
                    <p>{desc}</p>
                    <div class="empty-actions">
                        <a href="/" class="btn btn-ghost btn-sm">{lang.reset_search()}</a>
                    </div>
                </div>
            }
            .into_any()
        } else if let Some(f) = scope.format.filter(|f| !f.trim().is_empty() && f != "all") {
            let format_title = if lang == Language::Fr {
                "Aucun ebook pour ce format"
            } else {
                "No ebooks for this format"
            };
            let format_desc = if lang == Language::Fr {
                format!(
                    "Aucun livre n'est actuellement disponible au format {}.",
                    f.to_uppercase()
                )
            } else {
                format!(
                    "No books currently available in {} format.",
                    f.to_uppercase()
                )
            };
            let show_all = if lang == Language::Fr {
                "Afficher tous les formats"
            } else {
                "Show all formats"
            };
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon"><Icon name=IconName::Library /></span>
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
                    <span class="empty-icon"><Icon name=IconName::Library /></span>
                    <h2>{lang.empty_library_title()}</h2>
                    <p>{lang.empty_library_desc()}</p>
                    <div class="empty-actions">
                        <AddBookButton lang=lang.island_lang() class="btn btn-primary".to_string() hint=None />
                    </div>
                </div>
            }
            .into_any()
        }
    } else {
        let cards = books
            .into_iter()
            .map(|book| view! { <BookCard book=book lang=lang can_delete=can_delete /> })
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
            {skip_link}
            {content}
            {shown_pager.map(|state| view! { <CatalogPager state=state lang=lang /> })}
        </section>
    }
}
