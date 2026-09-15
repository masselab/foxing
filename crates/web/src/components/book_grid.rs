use crate::components::book_card::BookCard;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookGrid(
    books: Vec<BookSummary>,
    #[prop(default = None)] query: Option<String>,
    #[prop(default = None)] format_filter: Option<String>,
) -> impl IntoView {
    let content = if books.is_empty() {
        if let Some(q) = query.filter(|q| !q.trim().is_empty()) {
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"🔍"</span>
                    <h2>"Aucun résultat trouvé"</h2>
                    <p>{format!("Aucun ebook ne correspond à votre recherche « {} ».", q)}</p>
                    <div class="empty-actions">
                        <a href="/" class="btn btn-ghost btn-sm">"Réinitialiser la recherche"</a>
                    </div>
                </div>
            }
            .into_any()
        } else if let Some(f) = format_filter.filter(|f| !f.trim().is_empty() && f != "all") {
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"📂"</span>
                    <h2>"Aucun ebook pour ce format"</h2>
                    <p>{format!("Aucun livre n'est actuellement disponible au format {}.", f.to_uppercase())}</p>
                    <div class="empty-actions">
                        <a href="/" class="btn btn-ghost btn-sm">"Afficher tous les formats"</a>
                    </div>
                </div>
            }
            .into_any()
        } else {
            view! {
                <div class="empty-state" role="status" aria-live="polite">
                    <span class="empty-icon" aria-hidden="true">"📚"</span>
                    <h2>"Votre bibliothèque est vide"</h2>
                    <p>"Téléversez votre premier ebook (EPUB ou PDF) ci-dessus pour démarrer."</p>
                    <div class="empty-actions">
                        <button
                            type="button"
                            class="btn btn-primary"
                            onclick="document.getElementById('hidden-file-input').click()"
                            aria-label="Ajouter un premier ebook"
                        >
                            <span aria-hidden="true">"＋"</span>
                            "Ajouter un livre"
                        </button>
                    </div>
                </div>
            }
            .into_any()
        }
    } else {
        let cards = books
            .into_iter()
            .map(|book| view! { <BookCard book=book /> })
            .collect::<Vec<_>>();
        view! {
            <div class="book-grid">
                {cards}
            </div>
        }
        .into_any()
    };

    view! {
        <section id="catalog-section" class="catalog-section">
            {content}
        </section>
    }
}
