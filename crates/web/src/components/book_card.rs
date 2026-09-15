use crate::components::BookModal;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookCard(book: BookSummary) -> impl IntoView {
    let title = book.title.clone();
    let book_id_str = book.id.to_string();
    let modal_trigger_script = format!("document.getElementById('modal-{}').showModal()", book.id);
    let modal_aria_label = format!("Voir les détails de {}", title);

    let cover_view = if book.cover_path.is_some() {
        let cover_url = format!("/api/covers/{}", book.id);
        let img_title = title.clone();
        view! {
            <img src={cover_url} alt={img_title} class="book-cover" loading="lazy" />
        }
        .into_any()
    } else {
        view! {
            <div class="placeholder-cover">
                <span class="icon" aria-hidden="true">"📖"</span>
                <span class="format-badge">"EBOOK"</span>
            </div>
        }
        .into_any()
    };

    let download_links = book
        .file_ids
        .iter()
        .zip(book.formats.iter())
        .map(|(file_id, format)| {
            let url = format!("/api/books/{file_id}/download");
            let label = format.to_string();
            let aria_label = format!("Télécharger {} au format {}", title, label);
            view! {
                <a href={url} class="btn btn-secondary btn-sm btn-download" download aria-label={aria_label}>
                    <span aria-hidden="true">"📥 "</span>
                    {label}
                </a>
            }
        })
        .collect::<Vec<_>>();

    let primary_file_id = book.file_ids.first().copied();
    let read_link = primary_file_id.map(|fid| {
        let read_url = format!("/reader/{fid}");
        let read_aria_label = format!("Lire {}", title);
        view! {
            <a href={read_url} class="btn btn-secondary btn-sm btn-read" aria-label={read_aria_label} title="Lire dans le lecteur web">
                <span aria-hidden="true">"📖 "</span>
                "Lire"
            </a>
        }
    });

    let format_badges = book
        .formats
        .iter()
        .map(|f| {
            view! {
                <span class="card-format-tag">{f.to_string()}</span>
            }
        })
        .collect::<Vec<_>>();

    let desc_preview = book.description.as_ref().map(|desc| {
        let text = if desc.len() > 100 {
            format!(
                "{}…",
                &desc[..desc
                    .char_indices()
                    .nth(100)
                    .map(|(i, _)| i)
                    .unwrap_or(desc.len())]
            )
        } else {
            desc.clone()
        };
        view! {
            <p class="book-desc-preview" title={desc.clone()}>{text}</p>
        }
    });

    view! {
        <article class="book-card" data-book-id=book_id_str>
            <div class="cover-wrapper" onclick={modal_trigger_script.clone()} style="cursor: pointer;">
                {cover_view}
            </div>
            <div class="book-details">
                <div class="card-format-tags">
                    {format_badges}
                </div>
                <h3 class="book-title" title=book.title.clone() onclick={modal_trigger_script.clone()} style="cursor: pointer;">{book.title.clone()}</h3>
                <p class="book-author">{book.author_name.clone()}</p>
                {desc_preview}
                <div class="card-actions">
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm btn-details"
                        onclick={modal_trigger_script}
                        aria-label={modal_aria_label}
                    >
                        <span aria-hidden="true">"ℹ️ "</span>
                        "Détails"
                    </button>
                    <div class="download-actions">
                        {read_link}
                        {download_links}
                    </div>
                </div>
            </div>
            <BookModal book=book />
        </article>
    }
}
