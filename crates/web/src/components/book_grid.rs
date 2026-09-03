use crate::components::book_card::BookCard;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookGrid(books: Vec<BookSummary>) -> impl IntoView {
    let is_empty = books.is_empty();

    view! {
        <section class="catalog-section">
            {if is_empty {
                view! {
                    <div class="empty-state">
                        <span class="empty-icon">"📚"</span>
                        <h2>"Votre bibliothèque est vide"</h2>
                        <p>"Téléversez votre premier ebook (EPUB ou PDF) ci-dessus pour démarrer."</p>
                    </div>
                }.into_any()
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
