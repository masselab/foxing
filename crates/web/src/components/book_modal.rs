use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookModal(book: BookSummary) -> impl IntoView {
    let modal_id = format!("modal-{}", book.id);
    let title = book.title.clone();
    let author = book.author_name.clone();
    let date_str = book.created_at.format("%d/%m/%Y").to_string();

    let cover_view = if book.cover_path.is_some() {
        let cover_url = format!("/api/covers/{}", book.id);
        let img_alt = format!("Couverture de {}", title);
        view! {
            <img src={cover_url} alt={img_alt} class="modal-cover" loading="lazy" />
        }
        .into_any()
    } else {
        view! {
            <div class="modal-placeholder-cover">
                <span class="icon" aria-hidden="true">"📖"</span>
                <span class="format-badge">"EBOOK"</span>
            </div>
        }
        .into_any()
    };

    let action_links = book
        .file_ids
        .iter()
        .zip(book.formats.iter())
        .map(|(file_id, format)| {
            let read_url = format!("/reader/{file_id}");
            let download_url = format!("/api/books/{file_id}/download");
            let label = format.to_string();
            let read_aria = format!("Lire {} en ligne au format {}", title, label);
            let dl_aria = format!("Télécharger {} au format {}", title, label);
            view! {
                <div class="modal-file-action-row" style="display: flex; gap: 0.5rem; flex-wrap: wrap;">
                    <a href={read_url} class="btn btn-primary btn-read-modal" aria-label={read_aria}>
                        <span aria-hidden="true">"📖 "</span>
                        {format!("Lire ({label})")}
                    </a>
                    <a href={download_url} class="btn btn-ghost btn-download-modal" download aria-label={dl_aria}>
                        <span aria-hidden="true">"📥 "</span>
                        {format!("Télécharger ({label})")}
                    </a>
                </div>
            }
        })
        .collect::<Vec<_>>();

    let description_view = if let Some(desc) = book.description {
        view! {
            <div class="modal-synopsis">
                <h4>"Résumé"</h4>
                <p class="synopsis-text">{desc}</p>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="modal-synopsis modal-synopsis-empty">
                <p>"Aucun résumé disponible pour cet ebook."</p>
            </div>
        }
        .into_any()
    };

    let close_script = format!("document.getElementById('{modal_id}').close()");

    view! {
        <dialog id={modal_id} class="book-modal-dialog" onclick="if (event.target === this) this.close()">
            <div class="modal-card">
                <div class="modal-header">
                    <h3 class="modal-title">{title}</h3>
                    <button
                        type="button"
                        class="btn-modal-close"
                        onclick={close_script}
                        aria-label="Fermer la fiche détaillée"
                        title="Fermer (Échap)"
                    >
                        <span aria-hidden="true">"✕"</span>
                        <kbd class="kbd-hint">"Échap"</kbd>
                    </button>
                </div>
                <div class="modal-body">
                    <div class="modal-media">
                        {cover_view}
                    </div>
                    <div class="modal-info">
                        <p class="modal-meta">
                            <span class="meta-label">"Auteur : "</span>
                            <span class="meta-value">{author}</span>
                        </p>
                        <p class="modal-meta">
                            <span class="meta-label">"Ajouté le : "</span>
                            <span class="meta-value">{date_str}</span>
                        </p>
                        {description_view}
                        <div class="modal-actions">
                            {action_links}
                        </div>
                    </div>
                </div>
            </div>
        </dialog>
    }
}
