use crate::components::BookModal;
use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookCard(
    book: BookSummary,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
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

    let primary_file_id = book.file_ids.first().copied();
    let primary_format = book.formats.first().copied();

    let read_label = lang.read();
    let action_row = if let (Some(fid), Some(fmt)) = (primary_file_id, primary_format) {
        let read_url = format!("/reader/{fid}");
        let read_aria = format!("{} {}", read_label, title);
        let dl_url = format!("/api/books/{fid}/download");
        let dl_aria = format!("Télécharger {} au format {}", title, fmt);
        let dl_title = format!("Télécharger ({fmt})");
        let dl_label = fmt.to_string();
        view! {
            <div class="card-actions">
                <a href={read_url} class="btn btn-secondary btn-sm btn-read" aria-label={read_aria}>
                    <span aria-hidden="true">"📖 "</span>
                    {read_label}
                </a>
                <a href={dl_url} class="btn btn-secondary btn-sm btn-download" download aria-label={dl_aria} title={dl_title}>
                    <span aria-hidden="true">"📥 "</span>
                    {dl_label}
                </a>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="card-actions card-actions-single">
                <button
                    type="button"
                    class="btn btn-ghost btn-sm btn-details"
                    onclick={modal_trigger_script.clone()}
                    aria-label={modal_aria_label.clone()}
                >
                    <span aria-hidden="true">"ℹ️ "</span>
                    "Détails"
                </button>
            </div>
        }
        .into_any()
    };

    let format_badges = book
        .formats
        .iter()
        .map(|f| {
            view! {
                <span class="card-format-tag">{f.to_string()}</span>
            }
        })
        .collect::<Vec<_>>();

    let desc_preview = book.description.as_ref().map(|raw_desc| {
        let clean = domain::clean_html_description(raw_desc);
        let text = if clean.len() > 100 {
            format!(
                "{}…",
                &clean[..clean
                    .char_indices()
                    .nth(100)
                    .map(|(i, _)| i)
                    .unwrap_or(clean.len())]
            )
        } else {
            clean.clone()
        };
        view! {
            <p class="book-desc-preview" title={clean}>{text}</p>
        }
    });

    view! {
        <article class="book-card" data-book-id=book_id_str>
            <div class="cover-wrapper" onclick={modal_trigger_script.clone()} style="cursor: pointer;">
                {cover_view}
            </div>
            <div class="book-details">
                <div class="card-meta-row">
                    <div class="card-format-tags">
                        {format_badges}
                    </div>
                    <button
                        type="button"
                        class="btn-card-info"
                        onclick={modal_trigger_script.clone()}
                        aria-label={modal_aria_label}
                        title="Détails"
                    >
                        <span aria-hidden="true">"ℹ️"</span>
                    </button>
                </div>
                <h3 class="book-title" title=book.title.clone() onclick={modal_trigger_script.clone()} style="cursor: pointer;">{book.title.clone()}</h3>
                <p class="book-author">{book.author_name.clone()}</p>
                {desc_preview}
                {action_row}
            </div>
            <BookModal book=book lang=lang />
        </article>
    }
}
