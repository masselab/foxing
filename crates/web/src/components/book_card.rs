use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookCard(book: BookSummary) -> impl IntoView {
    let cover_url = if book.cover_path.is_some() {
        format!("/api/covers/{}", book.id)
    } else {
        String::new()
    };
    let has_cover = !cover_url.is_empty();

    let title = book.title.clone();
    let download_links = book
        .file_ids
        .iter()
        .zip(book.formats.iter())
        .map(|(file_id, format)| {
            let url = format!("/api/books/{file_id}/download");
            let label = format.to_string();
            let aria_label = format!("Télécharger {} au format {}", title, label);
            view! {
                <a href={url} class="btn-download" download aria-label={aria_label}>
                    <span aria-hidden="true">"📥 "</span>
                    {label}
                </a>
            }
        })
        .collect::<Vec<_>>();

    view! {
        <article class="book-card">
            <div class="cover-wrapper">
                {if has_cover {
                    view! {
                        <img src={cover_url} alt={book.title.clone()} class="book-cover" loading="lazy" />
                    }.into_any()
                } else {
                    view! {
                        <div class="placeholder-cover">
                            <span class="icon" aria-hidden="true">"📖"</span>
                            <span class="format-badge">"EBOOK"</span>
                        </div>
                    }.into_any()
                }}
            </div>
            <div class="book-details">
                <h3 class="book-title" title=book.title.clone()>{book.title.clone()}</h3>
                <p class="book-author">{book.author_name}</p>
                <div class="download-actions">
                    {download_links}
                </div>
            </div>
        </article>
    }
}
