use crate::components::book_card::BookCard;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookGrid(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
) -> impl IntoView {
    let is_empty = books.is_empty();
    let has_query = query.as_ref().map(|q| !q.trim().is_empty()).unwrap_or(false);

    view! {
        <section class="catalog-section">
            {if is_empty {
                if has_query {
                    let q = query.unwrap_or_default();
                    view! {
                        <div class="empty-state" role="status" aria-live="polite">
                            <span class="empty-icon" aria-hidden="true">"🔍"</span>
                            <h2>"Aucun résultat trouvé"</h2>
                            <p>{format!("Aucun ebook ne correspond à votre recherche « {} ».", q)}</p>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="empty-state" role="status" aria-live="polite">
                            <span class="empty-icon" aria-hidden="true">"📚"</span>
                            <h2>"Votre bibliothèque est vide"</h2>
                            <p>"Téléversez votre premier ebook (EPUB ou PDF) ci-dessus pour démarrer."</p>
                        </div>
                    }.into_any()
                }
            } else {
                view! {
                    <div class="book-grid">
                        {books.into_iter().map(|book| {
                            view! { <BookCard book=book /> }
                        }).collect::<Vec<_>>()}
                    </div>
                }.into_any()
            }}
        </section>
    }
}
